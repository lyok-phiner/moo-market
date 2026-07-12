use std::sync::mpsc;
use std::thread;

use crate::{IpcRequest, IpcResponse, JsonIpcCodec, Security, WatchlistModifyOperation};

#[derive(Debug, Clone)]
pub(super) struct PendingWatchlistMutation {
    pub request_id: u64,
    pub symbol: Security,
    #[allow(dead_code)]
    pub operation: WatchlistModifyOperation,
    #[allow(dead_code)]
    pub started_at: std::time::Instant,
}

#[derive(Debug, Clone)]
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
    #[allow(dead_code)]
    Timeout {
        request_id: u64,
        symbol: Security,
        operation: WatchlistModifyOperation,
    },
}

impl WatchlistMutationOutcome {
    pub fn request_id(&self) -> u64 {
        match self {
            Self::Success { request_id, .. }
            | Self::Error { request_id, .. }
            | Self::Timeout { request_id, .. } => *request_id,
        }
    }

    pub fn symbol(&self) -> &Security {
        match self {
            Self::Success { symbol, .. }
            | Self::Error { symbol, .. }
            | Self::Timeout { symbol, .. } => symbol,
        }
    }

    pub fn operation(&self) -> WatchlistModifyOperation {
        match self {
            Self::Success { operation, .. }
            | Self::Error { operation, .. }
            | Self::Timeout { operation, .. } => *operation,
        }
    }
}

/// Spawn a background thread to perform a watchlist mutation IPC request.
/// Returns immediately. The result is sent back through the provided sender.
pub(super) fn dispatch_watchlist_mutation(
    socket_path: String,
    operation: WatchlistModifyOperation,
    symbol: Security,
    request_id: u64,
    tx: mpsc::Sender<WatchlistMutationOutcome>,
) {
    thread::spawn(move || {
        let codec = JsonIpcCodec;
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(err) => {
                let _ = tx.send(WatchlistMutationOutcome::Error {
                    request_id,
                    symbol,
                    operation,
                    message: format!("runtime init failed: {err}"),
                });
                return;
            }
        };
        let outcome = rt.block_on(async move {
            match crate::client::send_recv(
                &socket_path,
                &codec,
                IpcRequest::ModifyConfiguredWatchlist {
                    request_id: Some(request_id),
                    operation,
                    symbols: vec![symbol.clone()],
                },
            )
            .await
            {
                Ok(IpcResponse::WatchlistModified { .. }) => WatchlistMutationOutcome::Success {
                    request_id,
                    symbol,
                    operation,
                },
                Ok(IpcResponse::WatchlistError { message, .. }) => {
                    WatchlistMutationOutcome::Error {
                        request_id,
                        symbol,
                        operation,
                        message,
                    }
                }
                Ok(other) => WatchlistMutationOutcome::Error {
                    request_id,
                    symbol,
                    operation,
                    message: format!("unexpected response: {other:?}"),
                },
                Err(e) => WatchlistMutationOutcome::Error {
                    request_id,
                    symbol,
                    operation,
                    message: e,
                },
            }
        });
        let _ = tx.send(outcome);
    });
}
