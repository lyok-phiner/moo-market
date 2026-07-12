use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{IpcRequest, IpcResponse, JsonIpcCodec, Security, WatchlistModifyOperation};

const MUTATION_TIMEOUT: Duration = Duration::from_secs(10);

/// A mutation command sent to the background worker.
pub(super) struct WatchlistMutationCommand {
    pub request_id: u64,
    pub symbol: Security,
    pub operation: WatchlistModifyOperation,
    pub socket_path: String,
}

#[derive(Debug, Clone)]
pub(super) struct PendingWatchlistMutation {
    pub request_id: u64,
    pub symbol: Security,
    #[allow(dead_code)]
    pub operation: WatchlistModifyOperation,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(super) enum WatchlistMutationOutcome {
    Success {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
    },
    Error {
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
    #[allow(dead_code)]
    ConnectionLost {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
    },
    #[allow(dead_code)]
    StaleLateResponse { request_id: u64 },
}

impl WatchlistMutationOutcome {
    pub fn request_id(&self) -> u64 {
        match self {
            Self::Success { request_id, .. }
            | Self::Error { request_id, .. }
            | Self::Timeout { request_id, .. }
            | Self::ConnectionLost { request_id, .. } => *request_id,
            Self::StaleLateResponse { request_id } => *request_id,
        }
    }
    pub fn symbol(&self) -> &Security {
        match self {
            Self::Success { symbol, .. }
            | Self::Error { symbol, .. }
            | Self::Timeout { symbol, .. }
            | Self::ConnectionLost { symbol, .. } => symbol,
            Self::StaleLateResponse { .. } => panic!("no symbol"),
        }
    }
    pub fn operation(&self) -> WatchlistModifyOperation {
        match self {
            Self::Success { operation, .. }
            | Self::Error { operation, .. }
            | Self::Timeout { operation, .. }
            | Self::ConnectionLost { operation, .. } => *operation,
            Self::StaleLateResponse { .. } => panic!("no operation"),
        }
    }
}

pub(super) fn start_mutation_worker(
    outcome_tx: mpsc::Sender<WatchlistMutationOutcome>,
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
            let sym_for_send = cmd.symbol.clone();
            let sym_for_timeout = cmd.symbol.clone();
            let sym_for_error = cmd.symbol.clone();
            let sym_for_success = cmd.symbol;
            let outcome = rt.block_on(async {
                tokio::time::timeout(MUTATION_TIMEOUT, async {
                    match crate::client::send_recv(
                        &path,
                        &codec,
                        IpcRequest::ModifyConfiguredWatchlist {
                            request_id: Some(request_id),
                            operation,
                            symbols: vec![sym_for_send],
                        },
                    )
                    .await
                    {
                        Ok(IpcResponse::WatchlistModified { .. }) => {
                            WatchlistMutationOutcome::Success {
                                request_id,
                                symbol: sym_for_success,
                                operation,
                            }
                        }
                        Ok(IpcResponse::WatchlistError { message, .. }) => {
                            WatchlistMutationOutcome::Error {
                                request_id,
                                symbol: sym_for_error,
                                operation,
                                message,
                            }
                        }
                        Ok(other) => WatchlistMutationOutcome::Error {
                            request_id,
                            symbol: sym_for_error,
                            operation,
                            message: format!("unexpected response: {other:?}"),
                        },
                        Err(e) => WatchlistMutationOutcome::Error {
                            request_id,
                            symbol: sym_for_error,
                            operation,
                            message: e,
                        },
                    }
                })
                .await
                .unwrap_or(WatchlistMutationOutcome::Timeout {
                    request_id,
                    symbol: sym_for_timeout,
                    operation,
                })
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
