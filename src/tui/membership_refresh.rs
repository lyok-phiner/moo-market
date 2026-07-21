use std::{sync::mpsc, time::Duration};

use super::watchlist_membership::{MembershipResponse, PendingWatchlistMembershipRequest};
use crate::{client::with_ipc_runtime, IpcRequest, IpcResponse};

use super::ipc_connection::TuiIpcConnection;

pub struct MembershipRefreshWorker {
    tx: mpsc::Sender<(String, PendingWatchlistMembershipRequest)>,
    rx: mpsc::Receiver<MembershipResponse>,
}

impl MembershipRefreshWorker {
    pub fn start(timeout: Duration) -> Self {
        let (tx, command_rx) = mpsc::channel::<(String, PendingWatchlistMembershipRequest)>();
        let (response_tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok((socket, pending)) = command_rx.recv() {
                let connection = TuiIpcConnection::new(socket);
                let result = with_ipc_runtime(|rt| {
                    let group_response = timed_request(
                        rt,
                        timeout,
                        &connection,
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
                                &connection,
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
    connection: &TuiIpcConnection,
    request: IpcRequest,
) -> Result<IpcResponse, String> {
    rt.block_on(async {
        tokio::time::timeout(timeout, connection.exchange(request))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ipc::IpcCodec, IpcMessage, JsonIpcCodec, Market, Security, WatchlistItem,
        WatchlistSecurityType,
    };
    use std::{path::PathBuf, time::Instant};

    fn socket_path() -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "moo-membership-refresh-{}-{nanos}.sock",
            std::process::id()
        ))
    }

    async fn receive_request(stream: &mut tokio::net::UnixStream) -> IpcRequest {
        let bytes = crate::ipc::read_framed_message(stream, crate::ipc::DEFAULT_MAX_FRAME_LEN)
            .await
            .unwrap();
        match JsonIpcCodec.decode(&bytes).unwrap() {
            IpcMessage::Request(request) => request,
            other => panic!("unexpected IPC message: {other:?}"),
        }
    }

    async fn send_response(stream: &mut tokio::net::UnixStream, response: IpcResponse) {
        let bytes = JsonIpcCodec
            .encode(&IpcMessage::Response(response))
            .unwrap();
        crate::ipc::write_framed_message(stream, &bytes)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn membership_refresh_preserves_two_request_payloads_and_order() {
        let socket = socket_path();
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let server = tokio::spawn(async move {
            let (mut group_stream, _) = listener.accept().await.unwrap();
            assert_eq!(
                receive_request(&mut group_stream).await,
                IpcRequest::GetConfiguredWatchlistGroup {
                    request_id: Some(71),
                }
            );
            send_response(
                &mut group_stream,
                IpcResponse::ConfiguredWatchlistGroup {
                    request_id: Some(71),
                    group_name: Some(crate::WatchlistGroupName::new("Tech").unwrap()),
                },
            )
            .await;

            let (mut members_stream, _) = listener.accept().await.unwrap();
            assert_eq!(
                receive_request(&mut members_stream).await,
                IpcRequest::GetConfiguredWatchlistSecurities {
                    request_id: Some(71),
                }
            );
            send_response(
                &mut members_stream,
                IpcResponse::WatchlistSecurities {
                    request_id: Some(71),
                    daemon_epoch: 8,
                    membership_version: 9,
                    connection_generation: 10,
                    group_name: crate::WatchlistGroupName::new("Tech").unwrap(),
                    securities: vec![WatchlistItem {
                        security: Security::new(Market::Us, "AAPL"),
                        name: Some("Apple".into()),
                        groups: vec!["Tech".into()],
                        security_type: WatchlistSecurityType::Equity,
                        is_us_market: true,
                        eligible_for_auto_subscribe: true,
                    }],
                },
            )
            .await;
        });

        let worker = MembershipRefreshWorker::start(Duration::from_secs(1));
        assert!(worker.dispatch(
            socket.to_string_lossy().to_string(),
            PendingWatchlistMembershipRequest {
                request_id: 71,
                started_at: Instant::now(),
                reason: crate::tui::watchlist_membership::MembershipRefreshReason::Manual,
            },
        ));
        let result = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match worker.try_recv() {
                    Ok(response) => break response,
                    Err(mpsc::TryRecvError::Empty) => {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => panic!("membership worker stopped"),
                }
            }
        })
        .await
        .expect("membership response timeout");
        assert_eq!(result.request_id, 71);
        assert_eq!(
            result.result.unwrap(),
            Some((
                8,
                9,
                10,
                crate::WatchlistGroupName::new("Tech").unwrap(),
                vec![Security::new(Market::Us, "AAPL")],
            ))
        );

        server.await.unwrap();
        std::fs::remove_file(socket).ok();
    }
}
