use moo::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, MooClient, MooConfig,
};
use tokio::net::UnixStream;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(socket_path) = std::env::var("MOO_IPC_SOCKET_PATH") {
        run_ipc(&socket_path).await
    } else {
        run_direct_opend().await
    }
}

async fn run_direct_opend() -> Result<(), Box<dyn std::error::Error>> {
    let client = MooClient::connect(MooConfig::from_env()?).await?;
    let _ = client.init_connect().await?;
    let groups = client.get_user_security_groups().await?;
    println!("groups={groups:#?}");
    let max_groups = std::env::var("MOO_WATCHLIST_MAX_GROUPS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(10);
    for group in groups.iter().take(max_groups) {
        let items = client.get_user_securities(&group.name).await?;
        let us_count = items.iter().filter(|item| item.is_us_market).count();
        let ignored_count = items.len().saturating_sub(us_count);
        println!(
            "group={} total={} us_items={} non_us_or_unsupported_ignored={}",
            group.name,
            items.len(),
            us_count,
            ignored_count
        );
        println!("items={items:#?}");
    }
    if std::env::var("MOO_ENABLE_WATCHLIST_WRITE").as_deref() == Ok("true")
        && std::env::var("MOO_PHASE010_TEST_WATCHLIST_WRITE").as_deref() == Ok("true")
    {
        println!("watchlist write test env is enabled, but no default mutation is performed");
    }
    Ok(())
}

async fn run_ipc(socket_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let codec = JsonIpcCodec;
    let mut stream = UnixStream::connect(socket_path).await?;
    println!("connected socket_path={socket_path}");
    send_request(
        &mut stream,
        &codec,
        IpcRequest::GetWatchlist {
            request_id: Some(10),
        },
    )
    .await?;
    println!("watchlist={:#?}", recv_response(&mut stream, &codec).await?);
    send_request(
        &mut stream,
        &codec,
        IpcRequest::GetStatus {
            request_id: Some(11),
        },
    )
    .await?;
    println!("status={:#?}", recv_response(&mut stream, &codec).await?);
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
