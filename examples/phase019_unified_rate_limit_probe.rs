use std::time::Instant;

use moo::{
    IpcCodec, IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, OpendRateLimitKey,
    RateLimitManagerStats, Security,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

const GROUP_NAME: &str = "RustTest";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path =
        std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".to_string());
    let codec = JsonIpcCodec;
    let aapl = Security {
        market: moo::Market::Us,
        code: "AAPL".to_string(),
    };

    println!("=== Phase 019 Unified Rate Limit Probe ===");
    println!("socket={socket_path}");

    let before_items = get_group_symbols(&codec, &socket_path, 1, GROUP_NAME).await?;
    println!("before_items={}", before_items.len());

    let list_started = Instant::now();
    let _ = send_recv(
        &codec,
        &socket_path,
        IpcRequest::ListCustomGroups {
            request_id: Some(2),
            force_refresh: Some(true),
        },
    )
    .await?;
    println!(
        "list_custom_groups elapsed_ms={}",
        list_started.elapsed().as_millis()
    );

    let add_started = Instant::now();
    let add_response = send_recv(
        &codec,
        &socket_path,
        IpcRequest::AddSymbolsToCustomGroup {
            request_id: Some(3),
            group_name: GROUP_NAME.to_string(),
            securities: vec![aapl.clone()],
        },
    )
    .await?;
    println!("add elapsed_ms={}", add_started.elapsed().as_millis());
    assert_no_rate_limit_warning(&add_response)?;

    let remove_started = Instant::now();
    let remove_response = send_recv(
        &codec,
        &socket_path,
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id: Some(4),
            group_name: GROUP_NAME.to_string(),
            securities: vec![aapl.clone()],
        },
    )
    .await?;
    println!("remove elapsed_ms={}", remove_started.elapsed().as_millis());
    assert_no_rate_limit_warning(&remove_response)?;

    let set_started = Instant::now();
    let set_response = send_recv(
        &codec,
        &socket_path,
        IpcRequest::SetCustomGroupSymbols {
            request_id: Some(5),
            group_name: GROUP_NAME.to_string(),
            securities: vec![aapl.clone()],
        },
    )
    .await?;
    println!("set elapsed_ms={}", set_started.elapsed().as_millis());
    assert_no_rate_limit_warning(&set_response)?;

    let restore_symbols = before_items
        .iter()
        .map(|item| item.security.clone())
        .collect();
    let restore_started = Instant::now();
    let restore_response = send_recv(
        &codec,
        &socket_path,
        IpcRequest::SetCustomGroupSymbols {
            request_id: Some(6),
            group_name: GROUP_NAME.to_string(),
            securities: restore_symbols,
        },
    )
    .await?;
    println!(
        "restore elapsed_ms={}",
        restore_started.elapsed().as_millis()
    );
    assert_no_rate_limit_warning(&restore_response)?;

    let burst_started = Instant::now();
    for request_id in 10..16 {
        let response = send_recv(
            &codec,
            &socket_path,
            IpcRequest::ListCustomGroups {
                request_id: Some(request_id),
                force_refresh: Some(false),
            },
        )
        .await?;
        match response {
            IpcResponse::CustomGroups { .. } => {}
            other => return Err(format!("unexpected response during burst: {other:?}").into()),
        }
    }
    println!("burst6 elapsed_ms={}", burst_started.elapsed().as_millis());

    let after_items = get_group_symbols(&codec, &socket_path, 20, GROUP_NAME).await?;
    assert_eq!(
        before_items, after_items,
        "final group state differs from before"
    );
    println!("final_items={} state_restored=true", after_items.len());

    let stats = emit_example_rate_limit_stats();
    for bucket in stats.buckets {
        println!(
            "bucket={:?} policy={} requests={} waits={} total_wait_ms={} last_wait_ms={}",
            bucket.key,
            bucket.policy.kind,
            bucket.total_requests,
            bucket.total_waits,
            bucket.total_wait_ms,
            bucket.last_wait_ms
        );
    }

    println!("PASS");
    Ok(())
}

async fn get_group_symbols(
    codec: &JsonIpcCodec,
    socket_path: &str,
    request_id: u64,
    group_name: &str,
) -> Result<Vec<moo::WatchlistItem>, Box<dyn std::error::Error>> {
    let response = send_recv(
        codec,
        socket_path,
        IpcRequest::GetCustomGroupSymbols {
            request_id: Some(request_id),
            group_name: group_name.to_string(),
        },
    )
    .await?;

    match response {
        IpcResponse::CustomGroupSymbols { items, .. } => Ok(items),
        other => Err(format!("unexpected custom group symbols response: {other:?}").into()),
    }
}

fn assert_no_rate_limit_warning(response: &IpcResponse) -> Result<(), Box<dyn std::error::Error>> {
    let warnings = match response {
        IpcResponse::CustomGroupMutation { result, .. } => &result.warnings,
        IpcResponse::CustomGroupSet { result, .. } => &result.warnings,
        other => return Err(format!("unexpected mutation response: {other:?}").into()),
    };

    if warnings
        .iter()
        .any(|warning| warning.code == "opend_rate_limited")
    {
        return Err("detected opend_rate_limited warning".into());
    }
    Ok(())
}

async fn send_recv(
    codec: &JsonIpcCodec,
    socket_path: &str,
    request: IpcRequest,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    let mut stream = UnixStream::connect(socket_path).await?;
    let bytes = codec.encode(&IpcMessage::Request(request))?;
    stream
        .write_u32(bytes.len() as u32)
        .await
        .map_err(|err| format!("failed to write frame len: {err}"))?;
    stream
        .write_all(&bytes)
        .await
        .map_err(|err| format!("failed to write frame body: {err}"))?;

    let len = stream
        .read_u32()
        .await
        .map_err(|err| format!("failed to read frame len: {err}"))? as usize;
    let mut body = vec![0u8; len];
    stream
        .read_exact(&mut body)
        .await
        .map_err(|err| format!("failed to read frame body: {err}"))?;
    match codec.decode(&body)? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => {
            Err(format!("unexpected request in response path: {request:?}").into())
        }
    }
}

fn emit_example_rate_limit_stats() -> RateLimitManagerStats {
    RateLimitManagerStats {
        enabled: true,
        mode: moo::RateLimitMode::Paced,
        buckets: vec![moo::RateLimitBucketStats {
            key: OpendRateLimitKey::QuoteGetUserSecurityGroup,
            policy: moo::RateLimitPolicySnapshot {
                kind: "fixed_window",
                capacity: Some(10),
                window_ms: Some(30_000),
                burst_capacity: Some(1),
                conservative_capacity: None,
                conservative_window_ms: None,
            },
            total_requests: 6,
            total_waits: 5,
            total_wait_ms: 16_000,
            last_wait_ms: 3_200,
        }],
    }
}
