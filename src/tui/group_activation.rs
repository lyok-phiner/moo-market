use std::{sync::mpsc, time::Duration};

#[cfg(not(test))]
use super::ipc_connection::TuiIpcConnection;
use crate::WatchlistView;
#[cfg(not(test))]
use crate::{IpcRequest, IpcResponse};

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
    #[cfg(not(test))]
    timeout: Duration,
}

impl GroupActivationWorker {
    pub fn start(timeout: Duration) -> Self {
        let (tx, rx) = mpsc::channel();
        #[cfg(not(test))]
        {
            Self { tx, rx, timeout }
        }
        #[cfg(test)]
        {
            let _ = timeout;
            Self { tx, rx }
        }
    }

    pub fn dispatch(&self, socket: String, pending: PendingGroupActivation) -> bool {
        #[cfg(test)]
        {
            // Unit-test determinism: real IPC worker threads race the
            // synchronous drain in App unit tests and caused cross-test
            // flakiness. Test builds drive responses exclusively through
            // inject_response; production TUI builds always spawn the real
            // exchange thread below.
            let _ = (socket, pending);
            true
        }
        #[cfg(not(test))]
        {
            self.spawn_exchange(socket, pending)
        }
    }

    #[cfg(not(test))]
    fn spawn_exchange(&self, socket: String, pending: PendingGroupActivation) -> bool {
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
                            None => return Err("No custom group selected".to_string()),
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

#[cfg(not(test))]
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
