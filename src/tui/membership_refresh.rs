use std::{sync::mpsc, time::Duration};

use super::watchlist_membership::{MembershipResponse, PendingWatchlistMembershipRequest};
use crate::{
    client::{send_recv_typed, with_ipc_runtime},
    IpcRequest, IpcResponse, JsonIpcCodec,
};

pub struct MembershipRefreshWorker {
    tx: mpsc::Sender<(String, PendingWatchlistMembershipRequest)>,
    rx: mpsc::Receiver<MembershipResponse>,
}

impl MembershipRefreshWorker {
    pub fn start(timeout: Duration) -> Self {
        let (tx, command_rx) = mpsc::channel::<(String, PendingWatchlistMembershipRequest)>();
        let (response_tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let codec = JsonIpcCodec;
            while let Ok((socket, pending)) = command_rx.recv() {
                let result = with_ipc_runtime(|rt| {
                    let group_response = timed_request(
                        rt,
                        timeout,
                        &socket,
                        &codec,
                        IpcRequest::GetConfiguredWatchlistGroup {
                            request_id: Some(pending.request_id),
                        },
                    )?;
                    match group_response {
                        IpcResponse::ConfiguredWatchlistGroup {
                            request_id,
                            group_name: None,
                        } if request_id == Some(pending.request_id) => Ok(None),
                        IpcResponse::ConfiguredWatchlistGroup {
                            request_id,
                            group_name: Some(group),
                        } if request_id == Some(pending.request_id) => {
                            let response = timed_request(
                                rt,
                                timeout,
                                &socket,
                                &codec,
                                IpcRequest::GetConfiguredWatchlistSecurities {
                                    request_id: Some(pending.request_id),
                                },
                            )?;
                            validate_response(pending.request_id, group, response).map(Some)
                        }
                        other => Err(format!("unexpected configured group response: {other:?}")),
                    }
                });
                let _ = response_tx.send(MembershipResponse {
                    request_id: pending.request_id,
                    result,
                });
            }
        });
        Self { tx, rx }
    }

    pub fn dispatch(&self, socket: String, pending: PendingWatchlistMembershipRequest) -> bool {
        self.tx.send((socket, pending)).is_ok()
    }
    pub fn try_recv(&self) -> Result<MembershipResponse, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

fn timed_request(
    rt: &tokio::runtime::Runtime,
    timeout: Duration,
    socket: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, String> {
    rt.block_on(async {
        tokio::time::timeout(timeout, send_recv_typed(socket, codec, request))
            .await
            .map_err(|_| "membership refresh timed out".to_string())?
            .map_err(|error| error.to_string())
    })
}

fn validate_response(
    expected_request_id: u64,
    expected_group: crate::WatchlistGroupName,
    response: IpcResponse,
) -> Result<
    (
        u64,
        u64,
        u64,
        crate::WatchlistGroupName,
        Vec<crate::Security>,
    ),
    String,
> {
    match response {
        IpcResponse::WatchlistSecurities {
            request_id,
            daemon_epoch,
            membership_version,
            connection_generation,
            group_name,
            securities,
        } if request_id == Some(expected_request_id) && group_name == expected_group => Ok((
            daemon_epoch,
            membership_version,
            connection_generation,
            group_name,
            securities.into_iter().map(|item| item.security).collect(),
        )),
        IpcResponse::WatchlistError {
            request_id,
            message,
        } if request_id == Some(expected_request_id) => Err(message),
        other => Err(format!("unexpected membership response: {other:?}")),
    }
}
