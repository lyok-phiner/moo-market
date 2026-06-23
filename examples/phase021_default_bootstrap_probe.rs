use moo::{IpcCodec, IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

const DEFAULT_GROUP_NAME: &str = "RustTest";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path =
        std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo-phase021.sock".into());
    let group_name =
        std::env::var("MOO_PHASE021_TEST_GROUP").unwrap_or_else(|_| DEFAULT_GROUP_NAME.into());
    let codec = JsonIpcCodec;

    println!("=== Phase 021 Default Bootstrap Probe ===");
    println!("socket={socket_path}");
    println!("group_name={group_name}");

    let status = send_recv(
        &codec,
        &socket_path,
        IpcRequest::GetStatus {
            request_id: Some(1),
        },
    )
    .await?;
    match status {
        IpcResponse::Status { status, .. } => {
            println!(
                "status subscription_count={} subscriber_count={} pending_unsubscribe_count={}",
                status.subscription_count,
                status.subscriber_count,
                status.pending_unsubscribe_count
            );
        }
        other => return Err(format!("unexpected status response: {other:?}").into()),
    }

    let groups_response = send_recv(
        &codec,
        &socket_path,
        IpcRequest::ListCustomGroups {
            request_id: Some(2),
            force_refresh: Some(true),
        },
    )
    .await?;
    let groups = match groups_response {
        IpcResponse::CustomGroups { groups, .. } => {
            println!("custom_groups_count={}", groups.len());
            for group in &groups {
                println!(
                    "custom_group name={} type={:?}",
                    group.name, group.group_type
                );
            }
            groups
        }
        other => return Err(format!("unexpected custom groups response: {other:?}").into()),
    };

    let group_items = send_recv(
        &codec,
        &socket_path,
        IpcRequest::GetCustomGroupSymbols {
            request_id: Some(3),
            group_name: group_name.clone(),
        },
    )
    .await?;
    match group_items {
        IpcResponse::CustomGroupSymbols { items, .. } => {
            println!("group_items_count={}", items.len());
            for item in &items {
                println!(
                    "group_item security={:?} groups={:?}",
                    item.security, item.groups
                );
            }
        }
        IpcResponse::CustomGroupError { message, .. } => {
            println!("group_read_error={message}");
        }
        other => return Err(format!("unexpected custom group symbols response: {other:?}").into()),
    }

    let watchlist = send_recv(
        &codec,
        &socket_path,
        IpcRequest::GetWatchlist {
            request_id: Some(4),
        },
    )
    .await?;
    match watchlist {
        IpcResponse::WatchlistSnapshot { snapshot, .. } => {
            println!("watchlist_source={:?}", snapshot.source);
            println!("watchlist_load_status={:?}", snapshot.load_status);
            println!("watchlist_groups_count={}", snapshot.groups.len());
            println!("watchlist_items_count={}", snapshot.items.len());
            println!(
                "watchlist_subscribed_count={}",
                snapshot.subscribed_from_watchlist.len()
            );
            println!("watchlist_warning_count={}", snapshot.warnings.len());
            for warning in &snapshot.warnings {
                println!(
                    "watchlist_warning code={} message={}",
                    warning.code, warning.message
                );
            }
            for group in &snapshot.groups {
                println!(
                    "watchlist_group name={} type={:?}",
                    group.name, group.group_type
                );
            }
        }
        other => return Err(format!("unexpected watchlist response: {other:?}").into()),
    }

    println!("PASS");
    drop(groups);
    Ok(())
}

async fn send_recv(
    codec: &JsonIpcCodec,
    socket_path: &str,
    request: IpcRequest,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    let mut stream = UnixStream::connect(socket_path).await?;
    let bytes = codec.encode(&IpcMessage::Request(request))?;
    stream.write_u32(bytes.len() as u32).await?;
    stream.write_all(&bytes).await?;

    let len = stream.read_u32().await? as usize;
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).await?;
    match codec.decode(&body)? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Event(_) => Err("unexpected event message; only Responses expected".into()),
        IpcMessage::Request(request) => {
            Err(format!("unexpected request in response path: {request:?}").into())
        }
    }
}
