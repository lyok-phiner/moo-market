use std::time::Duration;

use moo::{
    api::{Market, Security},
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, IpcMessage, IpcRequest, IpcResponse,
        JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
};
use tokio::net::UnixStream;

const GROUP_NAME: &str = "RustTest";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path =
        std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".to_string());

    let codec = JsonIpcCodec;
    let aapl = Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    };

    println!("=== Phase 018 Custom Group CRUD Live Probe ===");
    println!("socket_path={socket_path}");
    println!();

    // --- 1. ListCustomGroups ---
    println!("--- 1. ListCustomGroups ---");
    let groups = send_recv(
        &codec,
        &socket_path,
        IpcRequest::ListCustomGroups {
            request_id: Some(1),
            force_refresh: Some(true),
        },
    )
    .await?;
    match groups {
        IpcResponse::CustomGroups { request_id, groups } => {
            println!("  request_id={request_id:?} groups={}", groups.len());
            for g in &groups {
                println!("    {:?} type={:?}", g.name, g.group_type);
            }
            assert!(
                groups.iter().any(|g| g.name == GROUP_NAME),
                "Group {GROUP_NAME} not found!"
            );
        }
        other => {
            eprintln!("Unexpected response: {other:?}");
            std::process::exit(1);
        }
    }
    println!("  PASS");

    // --- 2. GetCustomGroupSymbols (before state) ---
    println!();
    println!("--- 2. GetCustomGroupSymbols (before state) ---");
    let before_items = send_recv(
        &codec,
        &socket_path,
        IpcRequest::GetCustomGroupSymbols {
            request_id: Some(2),
            group_name: GROUP_NAME.to_string(),
        },
    )
    .await?;
    let before_items = match before_items {
        IpcResponse::CustomGroupSymbols {
            request_id,
            group_name,
            items,
        } => {
            println!(
                "  request_id={request_id:?} group={group_name:?} items={}",
                items.len()
            );
            for item in &items {
                println!("    {:?} name={:?}", item.security, item.name);
            }
            items
        }
        other => {
            eprintln!("Unexpected response: {other:?}");
            std::process::exit(1);
        }
    };
    println!("  PASS");

    rate_limit_pause().await;

    // --- 3. AddSymbolsToCustomGroup ---
    println!();
    println!("--- 3. AddSymbolsToCustomGroup (US.AAPL) ---");
    let add_resp = send_recv(
        &codec,
        &socket_path,
        IpcRequest::AddSymbolsToCustomGroup {
            request_id: Some(3),
            group_name: GROUP_NAME.to_string(),
            securities: vec![aapl.clone()],
        },
    )
    .await?;
    match add_resp {
        IpcResponse::CustomGroupMutation {
            request_id: _,
            result,
        } => {
            println!("  status={:?}", result.status);
            println!("  changed={:?}", result.changed_symbols);
            println!("  warnings={:?}", result.warnings);
            let has_rate_limit = result
                .warnings
                .iter()
                .any(|w| w.code == "opend_rate_limited");
            assert!(!has_rate_limit, "Rate limit detected in Add!");
        }
        IpcResponse::CustomGroupError {
            request_id: _,
            group_name: _,
            message,
        } => {
            eprintln!("  Add failed: {message}");
            std::process::exit(1);
        }
        other => {
            eprintln!("Unexpected response: {other:?}");
            std::process::exit(1);
        }
    }
    println!("  PASS");

    rate_limit_pause().await;

    // --- 4. RemoveSymbolsFromCustomGroup ---
    println!();
    println!("--- 4. RemoveSymbolsFromCustomGroup (US.AAPL) ---");
    let remove_resp = send_recv(
        &codec,
        &socket_path,
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id: Some(4),
            group_name: GROUP_NAME.to_string(),
            securities: vec![aapl.clone()],
        },
    )
    .await?;
    match remove_resp {
        IpcResponse::CustomGroupMutation {
            request_id: _,
            result,
        } => {
            println!("  status={:?}", result.status);
            println!("  changed={:?}", result.changed_symbols);
            println!("  warnings={:?}", result.warnings);
            let has_rate_limit = result
                .warnings
                .iter()
                .any(|w| w.code == "opend_rate_limited");
            assert!(!has_rate_limit, "Rate limit detected in Remove!");
        }
        IpcResponse::CustomGroupError {
            request_id: _,
            group_name: _,
            message,
        } => {
            eprintln!("  Remove failed: {message}");
            std::process::exit(1);
        }
        other => {
            eprintln!("Unexpected response: {other:?}");
            std::process::exit(1);
        }
    }
    println!("  PASS");

    rate_limit_pause().await;

    // --- 5. SetCustomGroupSymbols [AAPL] ---
    println!();
    println!("--- 5. SetCustomGroupSymbols [US.AAPL] ---");
    let set_result = send_recv(
        &codec,
        &socket_path,
        IpcRequest::SetCustomGroupSymbols {
            request_id: Some(5),
            group_name: GROUP_NAME.to_string(),
            securities: vec![aapl.clone()],
        },
    )
    .await?;
    let (set_added, set_removed, has_set_warnings) = match set_result {
        IpcResponse::CustomGroupSet {
            request_id: _,
            result,
        } => {
            println!("  status={:?}", result.status);
            println!("  added={:?}", result.added);
            println!("  removed={:?}", result.removed);
            println!("  warnings={:?}", result.warnings);
            let has_rate_limit = result
                .warnings
                .iter()
                .any(|w| w.code == "opend_rate_limited");
            assert!(!has_rate_limit, "Rate limit detected in Set!");
            (result.added, result.removed, !result.warnings.is_empty())
        }
        IpcResponse::CustomGroupError {
            request_id: _,
            group_name: _,
            message,
        } => {
            eprintln!("  Set failed: {message}");
            std::process::exit(1);
        }
        other => {
            eprintln!("Unexpected response: {other:?}");
            std::process::exit(1);
        }
    };
    println!(
        "  PASS (added={}, removed={}, warnings={})",
        set_added.len(),
        set_removed.len(),
        has_set_warnings
    );

    rate_limit_pause().await;

    // --- 6. Restore to initial state ---
    println!();
    println!("--- 6. Restore to before_state ---");
    let restore_symbols: Vec<Security> = before_items.iter().map(|i| i.security.clone()).collect();
    let restore_resp = send_recv(
        &codec,
        &socket_path,
        IpcRequest::SetCustomGroupSymbols {
            request_id: Some(6),
            group_name: GROUP_NAME.to_string(),
            securities: restore_symbols.clone(),
        },
    )
    .await?;
    match restore_resp {
        IpcResponse::CustomGroupSet {
            request_id: _,
            result,
        } => {
            println!("  status={:?}", result.status);
            println!("  desired={:?}", result.desired_symbols);
            println!("  after_items={:?}", result.after_items);
            println!("  warnings={:?}", result.warnings);
            let has_rate_limit = result
                .warnings
                .iter()
                .any(|w| w.code == "opend_rate_limited");
            assert!(!has_rate_limit, "Rate limit detected in Restore!");
        }
        IpcResponse::CustomGroupError {
            request_id: _,
            group_name: _,
            message,
        } => {
            eprintln!("  Restore failed: {message}");
            std::process::exit(1);
        }
        other => {
            eprintln!("Unexpected response: {other:?}");
            std::process::exit(1);
        }
    }
    println!("  PASS");

    rate_limit_pause().await;

    // --- 7. Final verification ---
    println!();
    println!("--- 7. Final verification ---");
    let final_resp = send_recv(
        &codec,
        &socket_path,
        IpcRequest::GetCustomGroupSymbols {
            request_id: Some(7),
            group_name: GROUP_NAME.to_string(),
        },
    )
    .await?;
    let final_items = match final_resp {
        IpcResponse::CustomGroupSymbols {
            request_id: _,
            group_name: _,
            items,
        } => {
            println!("  final items={}", items.len());
            for item in &items {
                println!("    {:?} name={:?}", item.security, item.name);
            }
            items
        }
        other => {
            eprintln!("Unexpected response: {other:?}");
            std::process::exit(1);
        }
    };

    assert_eq!(
        before_items.len(),
        final_items.len(),
        "Item count mismatch: before={} final={}",
        before_items.len(),
        final_items.len()
    );
    for b in &before_items {
        assert!(
            final_items.iter().any(|f| f.security == b.security),
            "Before item {:?} missing in final state",
            b.security
        );
    }
    assert!(
        !final_items.iter().any(|i| i.security == aapl),
        "AAPL still present in final state!"
    );
    println!(
        "  Before == Final: {} items, no AAPL residue",
        final_items.len()
    );
    println!("  PASS");

    println!();
    println!("=== Phase 018 Probe Complete — All PASS ===");
    Ok(())
}

/// Sleep between mutation steps to avoid OpenD rate limit (10 calls / 30s).
async fn rate_limit_pause() {
    let ms = std::env::var("MOO_PHASE018_PAUSE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(3500);
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

async fn send_recv(
    codec: &JsonIpcCodec,
    socket_path: &str,
    request: IpcRequest,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    let mut stream = UnixStream::connect(socket_path).await?;
    let bytes = codec.encode(&IpcMessage::Request(request))?;
    write_framed_message(&mut stream, &bytes).await?;
    let resp_bytes = read_framed_message(&mut stream, DEFAULT_MAX_FRAME_LEN).await?;
    match codec.decode(&resp_bytes)? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(r) => Err(format!("unexpected request: {r:?}").into()),
    }
}
