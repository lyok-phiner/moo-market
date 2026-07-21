use std::{sync::mpsc, time::Duration};

use crate::{IpcRequest, IpcResponse, WatchlistView};

use super::ipc_connection::TuiIpcConnection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingGroupActivation {
    pub generation: u64,
    pub group_name: Option<String>,
    pub started_at: std::time::Instant,
}

pub struct GroupActivationResponse {
    pub generation: u64,
    pub group_name: Option<String>,
    pub result: Result<WatchlistView, String>,
}

pub struct GroupActivationWorker {
    tx: mpsc::Sender<GroupActivationResponse>,
    rx: mpsc::Receiver<GroupActivationResponse>,
    timeout: Duration,
}

impl GroupActivationWorker {
    pub fn start(timeout: Duration) -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx, timeout }
    }

    pub fn dispatch(&self, socket: String, pending: PendingGroupActivation) -> bool {
        let tx = self.tx.clone();
        let timeout = self.timeout;
        std::thread::Builder::new()
            .name(format!("group-activation-{}", pending.generation))
            .spawn(move || {
                let result = crate::client::with_ipc_runtime(|rt| {
                    rt.block_on(async {
                        let request = match pending.group_name.as_deref() {
                            Some(group) => IpcRequest::GetWatchlistSecurities {
                                request_id: Some(pending.generation),
                                group_name: crate::WatchlistGroupName::new(group.to_string())
                                    .map_err(|_| format!("invalid Watchlist group: {group}"))?,
                            },
                            None => IpcRequest::GetWatchlistView {
                                request_id: Some(pending.generation),
                            },
                        };
                        let response = tokio::time::timeout(
                            timeout,
                            TuiIpcConnection::new(socket).exchange(request),
                        )
                        .await
                        .map_err(|_| "Watchlist group activation timed out".to_string())?
                        .map_err(|error| error.to_string())?;
                        activation_view(response)
                    })
                });
                let _ = tx.send(GroupActivationResponse {
                    generation: pending.generation,
                    group_name: pending.group_name,
                    result,
                });
            })
            .is_ok()
    }

    pub fn try_recv(&self) -> Result<GroupActivationResponse, mpsc::TryRecvError> {
        self.rx.try_recv()
    }

    #[cfg(test)]
    pub(crate) fn inject_response(&self, response: GroupActivationResponse) {
        self.tx
            .send(response)
            .expect("group-activation test receiver remains available");
    }
}

fn activation_view(response: IpcResponse) -> Result<WatchlistView, String> {
    match response {
        IpcResponse::WatchlistView { view, .. } => Ok(view),
        IpcResponse::WatchlistSecurities {
            group_name,
            securities,
            ..
        } => Ok(super::ipc_group_membership::view(
            group_name.as_str(),
            securities,
        )),
        IpcResponse::WatchlistError { message, .. } => Err(message),
        other => Err(format!("unexpected group activation response: {other:?}")),
    }
}
