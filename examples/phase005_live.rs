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
        "data/phase005-live-subscriptions.json",
        Duration::from_secs(60),
    ));
    service.start_push_router();

    let socket_path = PathBuf::from("/tmp/moo-phase005-live.sock");
    let server = IpcServer::new(
        Arc::clone(&service),
        IpcServerConfig {
            socket_path: socket_path.clone(),
        },
    );
    let server_task = tokio::spawn(async move { server.run().await });
    tokio::time::sleep(Duration::from_millis(100)).await;

    let aapl = Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    };
    let nvda = Security {
        market: Market::Us,
        code: "NVDA".to_string(),
    };
    let codec = JsonIpcCodec;
    let mut ipc_client = UnixStream::connect(&socket_path).await?;

    println!("scenario_setup_socket_path={socket_path:?}");
    send_request(
        &mut ipc_client,
        &codec,
        IpcRequest::Subscribe {
            request_id: Some(1),
            securities: vec![aapl.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    let subscribe_ack = recv_until_subscribe_ack(&mut ipc_client, &codec).await?;
    println!("subscribe_aapl_ack={subscribe_ack:?}");
    let first_push = recv_until_market_data(&mut ipc_client, &codec).await?;
    println!("subscribe_aapl_first_market_data={first_push:?}");
    let cached_aapl = service.snapshot(&aapl).await;
    println!("cached_aapl_before_get={cached_aapl:?}");
    println!("stats_after_subscribe={:?}", service.stats().await);

    let stats_before_cache_get = service.stats().await;
    send_request(
        &mut ipc_client,
        &codec,
        IpcRequest::GetSnapshot {
            request_id: Some(2),
            securities: vec![aapl.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    let cache_get = recv_response(&mut ipc_client, &codec).await?;
    let stats_after_cache_get = service.stats().await;
    println!("scenario1_cache_hit_response={cache_get:?}");
    println!("scenario1_stats_before_cache_get={stats_before_cache_get:?}");
    println!("scenario1_stats_after_cache_get={stats_after_cache_get:?}");
    println!(
        "scenario1_cache_after_get={:?}",
        service.snapshot(&aapl).await
    );

    let stats_before_miss_get = service.stats().await;
    let subscribers_before_miss = service.subscribers_for(&nvda, SubType::Basic).await;
    send_request(
        &mut ipc_client,
        &codec,
        IpcRequest::GetSnapshot {
            request_id: Some(3),
            securities: vec![nvda.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    let miss_get = recv_response(&mut ipc_client, &codec).await?;
    let stats_after_miss_get = service.stats().await;
    let subscribers_after_miss = service.subscribers_for(&nvda, SubType::Basic).await;
    println!("scenario2_cache_miss_response={miss_get:?}");
    println!("scenario2_stats_before_miss_get={stats_before_miss_get:?}");
    println!("scenario2_stats_after_miss_get={stats_after_miss_get:?}");
    println!("scenario2_subscribers_before_miss={subscribers_before_miss:?}");
    println!("scenario2_subscribers_after_miss={subscribers_after_miss:?}");
    println!(
        "scenario2_persisted_entries={:?}",
        service.persisted_entries().await
    );

    send_request(
        &mut ipc_client,
        &codec,
        IpcRequest::GetSnapshot {
            request_id: Some(4),
            securities: vec![aapl.clone(), nvda.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    let mixed_get = recv_response(&mut ipc_client, &codec).await?;
    println!("scenario3_mixed_response={mixed_get:?}");
    println!("scenario3_final_stats={:?}", service.stats().await);
    println!(
        "scenario3_final_subscribers aapl={:?} nvda={:?}",
        service.subscribers_for(&aapl, SubType::Basic).await,
        service.subscribers_for(&nvda, SubType::Basic).await
    );

    drop(ipc_client);
    tokio::time::sleep(Duration::from_millis(500)).await;
    server_task.abort();
    let _ = std::fs::remove_file(&socket_path);
    let _ = service.remove_subscriber(moo::SubscriberId(1)).await;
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

async fn recv_until_subscribe_ack(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    loop {
        let response = recv_response(stream, codec).await?;
        match response {
            IpcResponse::SubscribeAck { .. } => return Ok(response),
            other => println!("skipping_before_subscribe_ack={other:?}"),
        }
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
