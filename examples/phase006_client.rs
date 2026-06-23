use std::time::Duration;

use moo::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, Market, Security, SubType,
};
use tokio::net::UnixStream;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path = std::env::var("MOO_IPC_SOCKET_PATH")
        .unwrap_or_else(|_| "/tmp/moo-phase006.sock".to_string());
    let codec = JsonIpcCodec;
    let mut stream = UnixStream::connect(&socket_path).await?;
    println!("connected socket_path={socket_path}");

    send_request(
        &mut stream,
        &codec,
        IpcRequest::GetStatus {
            request_id: Some(1),
        },
    )
    .await?;
    println!(
        "status_before={:?}",
        recv_response(&mut stream, &codec).await?
    );

    let aapl = Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    };
    send_request(
        &mut stream,
        &codec,
        IpcRequest::Subscribe {
            request_id: Some(2),
            securities: vec![aapl.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    println!(
        "subscribe_ack={:?}",
        recv_until_subscribe_ack(&mut stream, &codec).await?
    );
    println!(
        "market_data={:?}",
        recv_until_market_data(&mut stream, &codec).await?
    );

    send_request(
        &mut stream,
        &codec,
        IpcRequest::GetSnapshot {
            request_id: Some(3),
            securities: vec![aapl],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;
    println!(
        "snapshot={:?}",
        recv_until_snapshot(&mut stream, &codec).await?
    );

    send_request(
        &mut stream,
        &codec,
        IpcRequest::GetStatus {
            request_id: Some(4),
        },
    )
    .await?;
    println!(
        "status_after={:?}",
        recv_until_status(&mut stream, &codec).await?
    );

    let keep_open_ms = std::env::var("MOO_PHASE006_KEEP_OPEN_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(100);
    tokio::time::sleep(Duration::from_millis(keep_open_ms)).await;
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
        if matches!(response, IpcResponse::SubscribeAck { .. }) {
            return Ok(response);
        }
        println!("skipping_before_subscribe_ack={response:?}");
    }
}

async fn recv_until_market_data(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    loop {
        let response = recv_response(stream, codec).await?;
        if matches!(
            response,
            IpcResponse::MarketDataSnapshot { .. } | IpcResponse::MarketDataUpdate { .. }
        ) {
            return Ok(response);
        }
        println!("skipping_before_market_data={response:?}");
    }
}

async fn recv_until_snapshot(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    loop {
        let response = recv_response(stream, codec).await?;
        if matches!(response, IpcResponse::GetSnapshotResult { .. }) {
            return Ok(response);
        }
        println!("skipping_before_snapshot={response:?}");
    }
}

async fn recv_until_status(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    loop {
        let response = recv_response(stream, codec).await?;
        if matches!(response, IpcResponse::Status { .. }) {
            return Ok(response);
        }
        println!("skipping_before_status={response:?}");
    }
}
