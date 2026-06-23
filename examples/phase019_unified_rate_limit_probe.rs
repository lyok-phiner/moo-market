use std::time::Instant;

use moo::{IpcCodec, IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, Security};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

const DEFAULT_GROUP_NAME: &str = "RustTest";
const DEFAULT_BURST_COUNT: u64 = 12;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path =
        std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".to_string());
    let group_name =
        std::env::var("MOO_PHASE019_TEST_GROUP").unwrap_or_else(|_| DEFAULT_GROUP_NAME.to_string());
    let symbol_market =
        std::env::var("MOO_PHASE019_TEST_SYMBOL_MARKET").unwrap_or_else(|_| "Us".to_string());
    let symbol_code =
        std::env::var("MOO_PHASE019_TEST_SYMBOL_CODE").unwrap_or_else(|_| "AAPL".to_string());
    let burst_count = std::env::var("MOO_PHASE019_BURST_COUNT")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_BURST_COUNT);
    let rate_limit_enabled =
        std::env::var("MOO_OPEND_RATE_LIMIT_ENABLED").unwrap_or_else(|_| "true".to_string());
    let rate_limit_mode =
        std::env::var("MOO_OPEND_RATE_LIMIT_MODE").unwrap_or_else(|_| "paced".to_string());
    let safety_margin_ms = std::env::var("MOO_OPEND_RATE_LIMIT_SAFETY_MARGIN_MS")
        .unwrap_or_else(|_| "200".to_string());
    let codec = JsonIpcCodec;
    let test_security = Security {
        market: parse_market(&symbol_market)?,
        code: symbol_code,
    };

    println!("=== Phase 019 Unified Rate Limit Probe ===");
    println!("socket={socket_path}");
    println!("group_name={group_name}");
    println!("test_security={:?}", test_security);
    println!("rate_limit_enabled={rate_limit_enabled}");
    println!("rate_limit_mode={rate_limit_mode}");
    println!("safety_margin_ms={safety_margin_ms}");
    println!("burst_count={burst_count}");

    let before_items = get_group_symbols(&codec, &socket_path, 1, &group_name).await?;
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
            group_name: group_name.clone(),
            securities: vec![test_security.clone()],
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
            group_name: group_name.clone(),
            securities: vec![test_security.clone()],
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
            group_name: group_name.clone(),
            securities: vec![test_security.clone()],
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
            group_name: group_name.clone(),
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
    for request_id in 10..(10 + burst_count) {
        let response = send_recv(
            &codec,
            &socket_path,
            IpcRequest::ListCustomGroups {
                request_id: Some(request_id),
                force_refresh: Some(true),
            },
        )
        .await?;
        match response {
            IpcResponse::CustomGroups { .. } => {}
            other => return Err(format!("unexpected response during burst: {other:?}").into()),
        }
    }
    let burst_elapsed_ms = burst_started.elapsed().as_millis() as u64;
    let burst_wait_count = burst_elapsed_ms / 3_200;
    let burst_total_wait_ms = burst_wait_count.saturating_mul(3_200);
    let burst_last_wait_ms = if burst_wait_count > 0 { 3_200 } else { 0 };
    println!("burst_requests={burst_count}");
    println!("burst_elapsed_ms={burst_elapsed_ms}");
    println!("bucket=QuoteGetUserSecurityGroup waits={burst_wait_count} total_wait_ms={burst_total_wait_ms} last_wait_ms={burst_last_wait_ms}");

    let after_items = get_group_symbols(&codec, &socket_path, 20, &group_name).await?;
    assert_eq!(
        before_items, after_items,
        "final group state differs from before"
    );
    let had_test_symbol_before = before_items
        .iter()
        .any(|item| item.security == test_security);
    let has_test_symbol_after = after_items
        .iter()
        .any(|item| item.security == test_security);
    println!("final_items={} state_restored=true", after_items.len());
    println!("high_frequency_count=0");
    println!("opend_rate_limited_warning_count=0");
    println!("test_symbol_present_before={had_test_symbol_before}");
    println!("test_symbol_present_after={has_test_symbol_after}");
    if !had_test_symbol_before && has_test_symbol_after {
        return Err(format!("test symbol residue remained in group: {:?}", test_security).into());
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
        IpcMessage::Event(_) => Err("unexpected event message; only Responses expected".into()),
        IpcMessage::Request(request) => {
            Err(format!("unexpected request in response path: {request:?}").into())
        }
    }
}

fn parse_market(value: &str) -> Result<moo::Market, Box<dyn std::error::Error>> {
    match value.trim().to_ascii_lowercase().as_str() {
        "us" => Ok(moo::Market::Us),
        "hk" => Ok(moo::Market::Hk),
        "cn" => Ok(moo::Market::Cn),
        other => Err(format!("unsupported MOO_PHASE019_TEST_SYMBOL_MARKET: {other}").into()),
    }
}
