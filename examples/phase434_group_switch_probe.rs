use std::time::Instant;

use moo::{
    client::{send_recv_typed, with_ipc_runtime},
    IpcRequest, IpcResponse, JsonIpcCodec, WatchlistGroupName,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket = std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".into());
    let codec = JsonIpcCodec;
    with_ipc_runtime(|rt| {
        rt.block_on(async {
            let before = status(&socket, &codec, 4300).await?;
            for (id, label) in [
                (4301, "RustTest-cold"),
                (4302, "ETF-cold"),
                (4303, "RustTest-warm"),
                (4304, "ETF-warm"),
            ] {
                let group = label.split('-').next().expect("group label");
                let started = Instant::now();
                let response = send_recv_typed(
                    &socket,
                    &codec,
                    IpcRequest::GetWatchlistSecurities {
                        request_id: Some(id),
                        group_name: WatchlistGroupName::new(group.to_string()).unwrap(),
                    },
                )
                .await?;
                match response {
                    IpcResponse::WatchlistSecurities { securities, .. } => println!(
                        "{label} members={} latency_us={}",
                        securities.len(),
                        started.elapsed().as_micros()
                    ),
                    other => println!("{label} error={other:?}"),
                }
            }
            let after = status(&socket, &codec, 4305).await?;
            println!(
                "subscription_delta={} unsubscribe_delta={} subscription_count_delta={}",
                after
                    .stats
                    .opend_subscribe_requests
                    .saturating_sub(before.stats.opend_subscribe_requests),
                after
                    .stats
                    .opend_unsubscribe_requests
                    .saturating_sub(before.stats.opend_unsubscribe_requests),
                after.subscription_count as i64 - before.subscription_count as i64,
            );
            Ok::<(), Box<dyn std::error::Error>>(())
        })
    })
}

async fn status(
    socket: &str,
    codec: &JsonIpcCodec,
    id: u64,
) -> Result<moo::daemon::DaemonStatus, Box<dyn std::error::Error>> {
    match send_recv_typed(
        socket,
        codec,
        IpcRequest::GetStatus {
            request_id: Some(id),
        },
    )
    .await?
    {
        IpcResponse::Status { status, .. } => Ok(status),
        other => Err(format!("unexpected status response: {other:?}").into()),
    }
}
