use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{
    IpcRequest, IpcResponse, JsonIpcCodec, Security, WatchlistGroupName, WatchlistModifyOperation,
};

// ── request-id allocator ─────────────────────────────────────────────

pub(super) struct RequestIdAllocator {
    next: AtomicU64,
}

impl RequestIdAllocator {
    pub(super) fn new(start: u64) -> Self {
        Self {
            next: AtomicU64::new(start),
        }
    }
    pub(super) fn next_id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }
}

// ── command & outcome types ──────────────────────────────────────────

#[derive(Debug, Clone)]
pub(super) struct WatchlistMutationCommand {
    pub request_id: u64,
    pub symbol: Security,
    pub operation: WatchlistModifyOperation,
    pub socket_path: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(super) struct PendingWatchlistMutation {
    pub request_id: u64,
    pub symbol: Security,
    pub operation: WatchlistModifyOperation,
}

#[derive(Debug, Clone)]
pub(super) enum WatchlistMutationOutcome {
    Success {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
        #[allow(dead_code)]
        group_name: WatchlistGroupName,
    },
    RemoteError {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
        message: String,
    },
    Timeout {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
    },
    ConnectionLost {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
    },
    ProtocolMismatch {
        request_id: u64,
        #[allow(dead_code)]
        detail: String,
    },
}

impl WatchlistMutationOutcome {
    pub fn request_id(&self) -> u64 {
        match self {
            Self::Success { request_id, .. }
            | Self::RemoteError { request_id, .. }
            | Self::Timeout { request_id, .. }
            | Self::ConnectionLost { request_id, .. }
            | Self::ProtocolMismatch { request_id, .. } => *request_id,
        }
    }
    pub fn symbol(&self) -> &Security {
        match self {
            Self::Success { symbol, .. }
            | Self::RemoteError { symbol, .. }
            | Self::Timeout { symbol, .. }
            | Self::ConnectionLost { symbol, .. } => symbol,
            Self::ProtocolMismatch { .. } => panic!("no symbol"),
        }
    }
    pub fn operation(&self) -> WatchlistModifyOperation {
        match self {
            Self::Success { operation, .. }
            | Self::RemoteError { operation, .. }
            | Self::Timeout { operation, .. }
            | Self::ConnectionLost { operation, .. } => *operation,
            Self::ProtocolMismatch { .. } => panic!("no operation"),
        }
    }
}

// ── error classification ─────────────────────────────────────────────

fn classify_error(
    err: String,
    request_id: u64,
    symbol: Security,
    operation: WatchlistModifyOperation,
) -> WatchlistMutationOutcome {
    let lower = err.to_lowercase();
    if lower.contains("connect")
        || lower.contains("refused")
        || lower.contains("broken pipe")
        || lower.contains("eof")
        || lower.contains("connection reset")
        || lower.contains("not connected")
    {
        WatchlistMutationOutcome::ConnectionLost {
            request_id,
            symbol,
            operation,
        }
    } else if lower.contains("timeout") {
        WatchlistMutationOutcome::Timeout {
            request_id,
            symbol,
            operation,
        }
    } else {
        WatchlistMutationOutcome::RemoteError {
            request_id,
            symbol,
            operation,
            message: err,
        }
    }
}

// ── response validation ──────────────────────────────────────────────

fn validate_success_response(
    response: &IpcResponse,
    request_id: u64,
    expected_symbol: &Security,
    expected_op: WatchlistModifyOperation,
) -> Result<WatchlistGroupName, WatchlistMutationOutcome> {
    match response {
        IpcResponse::WatchlistModified {
            request_id: resp_id,
            group_name,
            operation,
            symbols,
            ..
        } => {
            if *resp_id != Some(request_id) {
                return Err(WatchlistMutationOutcome::ProtocolMismatch {
                    request_id,
                    detail: "request_id mismatch".into(),
                });
            }
            if *operation != expected_op {
                return Err(WatchlistMutationOutcome::ProtocolMismatch {
                    request_id,
                    detail: "operation mismatch".into(),
                });
            }
            if symbols.len() != 1 {
                return Err(WatchlistMutationOutcome::ProtocolMismatch {
                    request_id,
                    detail: format!("expected 1 symbol, got {}", symbols.len()),
                });
            }
            if symbols[0] != *expected_symbol {
                return Err(WatchlistMutationOutcome::ProtocolMismatch {
                    request_id,
                    detail: "symbol mismatch".into(),
                });
            }
            Ok(group_name.clone())
        }
        IpcResponse::WatchlistError { message, .. } => Err(WatchlistMutationOutcome::RemoteError {
            request_id,
            symbol: expected_symbol.clone(),
            operation: expected_op,
            message: message.clone(),
        }),
        other => Err(WatchlistMutationOutcome::ProtocolMismatch {
            request_id,
            detail: format!("unexpected response: {other:?}"),
        }),
    }
}

// ── worker ───────────────────────────────────────────────────────────

pub(super) fn start_mutation_worker(
    outcome_tx: mpsc::Sender<WatchlistMutationOutcome>,
    request_timeout: Duration,
) -> mpsc::Sender<WatchlistMutationCommand> {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WatchlistMutationCommand>();
    thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(_) => return,
        };
        loop {
            let cmd = match cmd_rx.recv() {
                Ok(cmd) => cmd,
                Err(_) => return,
            };
            let codec = JsonIpcCodec;
            let request_id = cmd.request_id;
            let operation = cmd.operation;
            let path = cmd.socket_path;
            let sym_inner = cmd.symbol.clone();
            let sym_timeout = cmd.symbol;
            let to = WatchlistMutationOutcome::Timeout {
                request_id,
                symbol: sym_timeout,
                operation,
            };
            let outcome = rt.block_on(async {
                let fut = async {
                    let resp = crate::client::send_recv(
                        &path,
                        &codec,
                        IpcRequest::ModifyConfiguredWatchlist {
                            request_id: Some(request_id),
                            operation,
                            symbols: vec![sym_inner.clone()],
                        },
                    )
                    .await;
                    match resp {
                        Ok(response) => {
                            match validate_success_response(
                                &response, request_id, &sym_inner, operation,
                            ) {
                                Ok(group_name) => WatchlistMutationOutcome::Success {
                                    request_id,
                                    symbol: sym_inner,
                                    operation,
                                    group_name,
                                },
                                Err(outcome) => outcome,
                            }
                        }
                        Err(err) => classify_error(err, request_id, sym_inner, operation),
                    }
                };
                tokio::time::timeout(request_timeout, fut)
                    .await
                    .unwrap_or(to)
            });
            if outcome_tx.send(outcome).is_err() {
                return;
            }
        }
    });
    cmd_tx
}

pub(super) fn dispatch_mutation(
    cmd_tx: &mpsc::Sender<WatchlistMutationCommand>,
    cmd: WatchlistMutationCommand,
) -> bool {
    cmd_tx.send(cmd).is_ok()
}
