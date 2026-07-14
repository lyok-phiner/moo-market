use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{
    IpcRequest, IpcResponse, IpcStage, IpcTransportError, JsonIpcCodec, Security,
    WatchlistGroupName, WatchlistModifyOperation,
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
    pub mutation_id: u64,
    pub base_membership_generation: u64,
    pub base_connection_generation: u64,
    pub symbol: Security,
    pub group_name: WatchlistGroupName,
    pub operation: WatchlistModifyOperation,
    pub socket_path: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(super) struct PendingWatchlistMutation {
    pub request_id: u64,
    pub symbol: Security,
    pub group_name: WatchlistGroupName,
    pub operation: WatchlistModifyOperation,
}

#[derive(Debug, Clone)]
pub(super) enum WatchlistMutationOutcome {
    Success {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
        group_name: WatchlistGroupName,
        confirmed_order: Vec<Security>,
        fence: crate::WatchlistMutationFence,
    },
    RemoteError {
        request_id: u64,
        symbol: Security,
        #[allow(dead_code)]
        operation: WatchlistModifyOperation,
        message: String,
    },
    Timeout {
        request_id: u64,
        symbol: Security,
        #[allow(dead_code)]
        operation: WatchlistModifyOperation,
    },
    ConnectionLost {
        request_id: u64,
        symbol: Security,
        #[allow(dead_code)]
        operation: WatchlistModifyOperation,
        #[allow(dead_code)]
        stage: IpcStage,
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
}

// ── typed error classification (no string matching) ──────────────────

/// Failure classes for watchlist mutations, determined by typed error inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WatchlistFailureClass {
    #[allow(dead_code)]
    Timeout,
    ConnectionLost,
    #[allow(dead_code)]
    RemoteError,
    ProtocolError,
    #[allow(dead_code)]
    LocalInfrastructureError,
}

/// Classify an [`IpcTransportError`] into a [`WatchlistFailureClass`]
/// using only typed fields — never string content.
pub(super) fn classify_transport_error(err: &IpcTransportError) -> WatchlistFailureClass {
    match err {
        IpcTransportError::UnexpectedEof { .. } => WatchlistFailureClass::ConnectionLost,
        IpcTransportError::Io { stage, kind, .. } => {
            if matches!(
                kind,
                std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::NotConnected
            ) {
                WatchlistFailureClass::ConnectionLost
            } else if *stage == IpcStage::Connect {
                // Any connect-stage I/O error (NotFound, PermissionDenied, etc.)
                // means the daemon is unreachable.
                WatchlistFailureClass::ConnectionLost
            } else {
                WatchlistFailureClass::ProtocolError
            }
        }
        IpcTransportError::Codec { .. } => WatchlistFailureClass::ProtocolError,
        IpcTransportError::UnexpectedResponse { .. } => WatchlistFailureClass::ProtocolError,
    }
}

/// Map an `IpcTransportError` to a `WatchlistMutationOutcome`.
fn transport_error_to_outcome(
    err: IpcTransportError,
    request_id: u64,
    symbol: Security,
    operation: WatchlistModifyOperation,
) -> WatchlistMutationOutcome {
    let class = classify_transport_error(&err);
    match class {
        WatchlistFailureClass::ConnectionLost => {
            let stage = match &err {
                IpcTransportError::UnexpectedEof { stage } => *stage,
                IpcTransportError::Io { stage, .. } => *stage,
                _ => IpcStage::Connect,
            };
            WatchlistMutationOutcome::ConnectionLost {
                request_id,
                symbol,
                operation,
                stage,
            }
        }
        WatchlistFailureClass::ProtocolError => WatchlistMutationOutcome::ProtocolMismatch {
            request_id,
            detail: err.to_string(),
        },
        WatchlistFailureClass::Timeout => WatchlistMutationOutcome::Timeout {
            request_id,
            symbol,
            operation,
        },
        WatchlistFailureClass::RemoteError => WatchlistMutationOutcome::RemoteError {
            request_id,
            symbol,
            operation,
            message: err.to_string(),
        },
        WatchlistFailureClass::LocalInfrastructureError => {
            WatchlistMutationOutcome::ProtocolMismatch {
                request_id,
                detail: err.to_string(),
            }
        }
    }
}

// ── response validation ──────────────────────────────────────────────

#[allow(clippy::result_large_err)]
fn validate_success_response(
    response: &IpcResponse,
    request_id: u64,
    expected_symbol: &Security,
    expected_group: &WatchlistGroupName,
    expected_op: WatchlistModifyOperation,
) -> Result<
    (
        WatchlistGroupName,
        Vec<Security>,
        crate::WatchlistMutationFence,
    ),
    WatchlistMutationOutcome,
> {
    match response {
        IpcResponse::WatchlistModified {
            request_id: resp_id,
            group_name,
            operation,
            symbols,
            confirmed_order,
            fence,
        } => {
            if *resp_id != Some(request_id) {
                return Err(WatchlistMutationOutcome::ProtocolMismatch {
                    request_id,
                    detail: format!("request_id mismatch: expected {request_id}, got {resp_id:?}"),
                });
            }
            if group_name != expected_group {
                return Err(WatchlistMutationOutcome::ProtocolMismatch {
                    request_id,
                    detail: format!(
                        "group mismatch: expected {}, got {}",
                        expected_group.as_str(),
                        group_name.as_str()
                    ),
                });
            }
            if *operation != expected_op {
                return Err(WatchlistMutationOutcome::ProtocolMismatch {
                    request_id,
                    detail: format!(
                        "operation mismatch: expected {expected_op:?}, got {operation:?}"
                    ),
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
                    detail: format!(
                        "symbol mismatch: expected {:?}, got {:?}",
                        expected_symbol, symbols[0]
                    ),
                });
            }
            Ok((group_name.clone(), confirmed_order.clone(), *fence))
        }
        IpcResponse::WatchlistError { message, .. } => Err(WatchlistMutationOutcome::RemoteError {
            request_id,
            symbol: expected_symbol.clone(),
            operation: expected_op,
            message: message.clone(),
        }),
        other => Err(WatchlistMutationOutcome::ProtocolMismatch {
            request_id,
            detail: format!("unexpected response variant: {other:?}"),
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
                Err(_) => return, // TUI dropped — shut down
            };
            let codec = JsonIpcCodec;
            let request_id = cmd.request_id;
            let mutation_id = cmd.mutation_id;
            let base_membership_generation = cmd.base_membership_generation;
            let base_connection_generation = cmd.base_connection_generation;
            let operation = cmd.operation;
            let group_name = cmd.group_name;
            let path = cmd.socket_path;
            let sym_inner = cmd.symbol.clone();
            let sym_timeout = cmd.symbol;
            let timeout_outcome = WatchlistMutationOutcome::Timeout {
                request_id,
                symbol: sym_timeout,
                operation,
            };
            let outcome = rt.block_on(async {
                let fut = async {
                    let resp = crate::client::send_recv_typed(
                        &path,
                        &codec,
                        IpcRequest::ModifyConfiguredWatchlist {
                            request_id: Some(request_id),
                            mutation_id,
                            base_membership_generation,
                            base_connection_generation,
                            group_name: group_name.clone(),
                            operation,
                            symbols: vec![sym_inner.clone()],
                        },
                    )
                    .await;
                    match resp {
                        Ok(response) => match validate_success_response(
                            &response,
                            request_id,
                            &sym_inner,
                            &group_name,
                            operation,
                        ) {
                            Ok((group_name, confirmed_order, fence)) => {
                                WatchlistMutationOutcome::Success {
                                    request_id,
                                    symbol: sym_inner,
                                    operation,
                                    group_name,
                                    confirmed_order,
                                    fence,
                                }
                            }
                            Err(outcome) => outcome,
                        },
                        Err(err) => {
                            transport_error_to_outcome(err, request_id, sym_inner, operation)
                        }
                    }
                };
                tokio::time::timeout(request_timeout, fut)
                    .await
                    .unwrap_or(timeout_outcome)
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

#[cfg(test)]
#[path = "watchlist_mutation_tests.rs"]
mod tests;
