use super::*;
use crate::ipc::{write_framed_message, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

fn spawn_fake_ipc_server(socket_path: &str, ready: Arc<AtomicBool>) -> thread::JoinHandle<()> {
    let path = socket_path.to_string();
    thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let _ = std::fs::remove_file(&path);
            let listener = tokio::net::UnixListener::bind(&path).unwrap();
            ready.store(true, Ordering::SeqCst);
            let (mut stream, _) = listener.accept().await.unwrap();
            let (mut reader, mut writer) = stream.split();
            let codec = JsonIpcCodec;
            let _bytes = read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN)
                .await
                .unwrap();
            let resp = IpcMessage::Response(IpcResponse::Status {
                request_id: Some(1),
                status: crate::DaemonStatus {
                    opend: Default::default(),
                    stats: moo_daemon_models::DaemonStats::default(),
                    subscriber_count: 0,
                    subscription_count: 0,
                    pending_unsubscribe_count: 0,
                    basic_quote_policy: crate::BasicQuotePolicyStats::default(),
                    order_book_policy: crate::OrderBookPolicyStats::default(),
                    ticker_policy: crate::TickerPolicyStats::default(),
                    kline_policy: crate::KlinePolicyStats::default(),
                    timeline_policy: crate::TimelinePolicyStats::default(),
                    startup_feed: moo_daemon_models::StartupFeedStatus::NotRun,
                    diagnostics: moo_daemon_models::DaemonDiagnosticsStatus {
                        startup_feed_force_fail: false,
                        core_symbols: Vec::new(),
                        watchlist_group_configured: false,
                        ..Default::default()
                    },
                    last_refresh: moo_daemon_models::RefreshStatus::NotRun,
                    rate_limit_status: vec![],
                    static_metadata_stale: false,
                    static_metadata_persistence: Default::default(),
                },
            });
            let bytes = codec.encode(&resp).unwrap();
            write_framed_message(&mut writer, &bytes).await.unwrap();
        });
    })
}

#[test]
fn with_ipc_runtime_executes_future_from_non_tokio_context() {
    let result = with_ipc_runtime(|rt| rt.block_on(async { 42 }));
    assert_eq!(result, 42);
}

#[test]
fn with_ipc_runtime_nested_calls_do_not_panic() {
    let r1 = with_ipc_runtime(|rt| rt.block_on(async { "a" }));
    let r2 = with_ipc_runtime(|rt| rt.block_on(async { "b" }));
    assert_eq!(r1, "a");
    assert_eq!(r2, "b");
}

#[test]
fn send_recv_works_via_ipc_runtime() {
    let dir = std::env::temp_dir().join(format!("moo-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let socket_path = dir.join("test-ipc.sock");
    let path_str = socket_path.to_str().unwrap().to_string();
    let _ = std::fs::remove_file(&path_str);

    let ready = Arc::new(AtomicBool::new(false));
    let ready_clone = ready.clone();
    let server = spawn_fake_ipc_server(&path_str, ready_clone);

    while !ready.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(10));
    }

    let result = with_ipc_runtime(|rt| {
        let codec = JsonIpcCodec;
        rt.block_on(send_recv(
            &path_str,
            &codec,
            IpcRequest::GetStatus {
                request_id: Some(1),
            },
        ))
    });

    match result {
        Ok(IpcResponse::Status { .. }) => {}
        Ok(other) => panic!("unexpected response: {other:?}"),
        Err(e) => panic!("send_recv failed: {e}"),
    }

    server.join().unwrap();
    let _ = std::fs::remove_file(&path_str);
}

#[test]
fn send_recv_returns_error_on_connection_refused() {
    let result = with_ipc_runtime(|rt| {
        rt.block_on(send_recv(
            "/tmp/nonexistent-test-socket-12345",
            &JsonIpcCodec,
            IpcRequest::GetStatus {
                request_id: Some(1),
            },
        ))
    });
    assert!(result.is_err());
}

#[test]
fn ensure_ipc_runtime_is_initialized_once() {
    let rt = ensure_ipc_runtime();
    let val = rt.block_on(async { 1 + 2 });
    assert_eq!(val, 3);
}

#[test]
fn list_custom_groups_returns_error_on_connection_refused() {
    let result =
        with_ipc_runtime(|rt| rt.block_on(list_custom_groups("/tmp/nonexistent-test-socket-list")));
    assert!(result.is_err());
}

#[test]
fn add_symbols_to_custom_group_returns_error_on_connection_refused() {
    let symbol = Security::new(crate::Market::Us, "GTLB");
    let result = with_ipc_runtime(|rt| {
        rt.block_on(add_symbols_to_custom_group(
            "/tmp/nonexistent-test-socket-add",
            "RustTest",
            vec![symbol],
        ))
    });
    assert!(result.is_err());
}

#[test]
fn get_snapshot_returns_error_on_connection_refused() {
    let symbol = Security::new(crate::Market::Us, "AAPL");
    let result = with_ipc_runtime(|rt| {
        rt.block_on(get_snapshot("/tmp/nonexistent-test-socket-snap", &symbol))
    });
    assert!(result.is_err());
}

#[test]
fn get_candles_view_returns_error_on_connection_refused() {
    let symbol = Security::new(crate::Market::Us, "AAPL");
    let result = with_ipc_runtime(|rt| {
        rt.block_on(get_candles_view(
            "/tmp/nonexistent-test-socket-candles",
            &symbol,
            KlinePeriod::Min3,
            10,
        ))
    });
    assert!(result.is_err());
}
