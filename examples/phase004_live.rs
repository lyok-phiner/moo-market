use std::{path::PathBuf, sync::Arc, time::Duration};

use moo::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    DaemonService, IpcMessage, IpcRequest, IpcResponse, IpcServer, IpcServerConfig, JsonIpcCodec,
    Market, MooClient, MooConfig, Security, SubType,
};
use tokio::net::UnixStream;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = MooConfig::from_env()?;
    println!("config={config:?}");
    let client = Arc::new(MooClient::connect(config).await?);
    let init = client.init_connect().await?;
    println!("init_connect={init:?}");

    let service = Arc::new(DaemonService::with_min_subscription_duration(
        Arc::clone(&client),
        "data/phase004-live-subscriptions.json",
        Duration::from_secs(60),
    ));
    let _push_routers = service.start_push_routers().await.expect("push routers");

    let socket_path = PathBuf::from("/tmp/moo-phase004-live.sock");
    let server = IpcServer::new(
        Arc::clone(&service),
        IpcServerConfig {
            socket_path: socket_path.clone(),
        },
    );
    let server_task = tokio::spawn(async move { server.run().await });
    tokio::time::sleep(Duration::from_millis(100)).await;

    let security = Security::new(Market::Us, "AAPL");
    let codec = JsonIpcCodec;

    println!("scenario1_daemon_started socket_path={socket_path:?}");

    let mut client_a = UnixStream::connect(&socket_path).await?;
    send_request(
        &mut client_a,
        &codec,
        IpcRequest::Subscribe {
            request_id: Some(1),
            securities: vec![security.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    let a_ack = recv_response(&mut client_a, &codec).await?;
    println!("scenario2_client_a_subscribe_ack={a_ack:?}");

    let a_update = recv_until_market_data(&mut client_a, &codec).await?;
    println!("scenario3_client_a_first_market_data={a_update:?}");
    println!("stats_after_client_a={:?}", service.stats().await);

    let mut client_b = UnixStream::connect(&socket_path).await?;
    send_request(
        &mut client_b,
        &codec,
        IpcRequest::Subscribe {
            request_id: Some(2),
            securities: vec![security.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    let b_ack = recv_response(&mut client_b, &codec).await?;
    println!("scenario4_client_b_subscribe_ack={b_ack:?}");
    let b_snapshot = recv_until_market_data(&mut client_b, &codec).await?;
    println!("scenario4_client_b_initial_snapshot={b_snapshot:?}");
    println!(
        "scenario4_stats_prove_single_opend_sub={:?}",
        service.stats().await
    );
    println!(
        "scenario4_subscribers_for={:?}",
        service.subscribers_for(&security, SubType::Basic).await
    );

    drop(client_a);
    tokio::time::sleep(Duration::from_millis(500)).await;
    println!(
        "scenario5_after_client_a_disconnect subscribers_for={:?} pending_unsubscribes={} stats={:?}",
        service.subscribers_for(&security, SubType::Basic).await,
        service.pending_unsubscribe_count().await,
        service.stats().await
    );

    drop(client_b);
    tokio::time::sleep(Duration::from_millis(500)).await;
    println!(
        "scenario6_after_client_b_disconnect subscribers_for={:?} pending_unsubscribes={} stats={:?}",
        service.subscribers_for(&security, SubType::Basic).await,
        service.pending_unsubscribe_count().await,
        service.stats().await
    );
    println!("scenario6_waiting_for_delayed_unsubscribe=65s");
    tokio::time::sleep(Duration::from_secs(65)).await;
    println!(
        "scenario6_after_delay pending_unsubscribes={} stats={:?} persisted_entries={:?}",
        service.pending_unsubscribe_count().await,
        service.stats().await,
        service.persisted_entries().await
    );

    server_task.abort();
    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}

async fn send_request(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = codec.encode(&IpcMessage::Request(request))?;
    write_framed_message(stream, &bytes).await?;
    Ok(())
}

async fn recv_response(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    let bytes = read_framed_message(stream, DEFAULT_MAX_FRAME_LEN).await?;
    match codec.decode(&bytes)? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(format!("unexpected request: {request:?}").into()),
        IpcMessage::Event(_) => Err("unexpected event message; only Requests are expected".into()),
    }
}

async fn recv_until_market_data(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    loop {
        let response = recv_response(stream, codec).await?;
        match response {
            IpcResponse::MarketDataSnapshot { .. } | IpcResponse::MarketDataUpdate { .. } => {
                return Ok(response)
            }
            other => println!("skipping_non_market_data_response={other:?}"),
        }
    }
}
