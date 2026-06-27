//! General-purpose IPC client helpers for one-shot request/response data fetching.
//!
//! This module contains:
//! - `send_recv`: low-level IPC send/receive helper
//! - Sub-operation helpers (status, watchlist, feeds, views)
//! - Custom group add/delete helpers
//! - `IpcPayload`: response data bundle
//!
//! It does NOT access OpenD, daemon internals, or subscribe to live events.
//!
//! These are one-shot request/response calls only.

use std::sync::OnceLock;

use crate::ipc::{
    read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
};
use crate::{
    DaemonStatus, IpcMessage, IpcRequest, IpcResponse, KlinePeriod, MarketDataFeed, Security,
    WatchlistGroupsView, WatchlistView,
};

// ---------------------------------------------------------------------------
// IpcPayload
// ---------------------------------------------------------------------------

/// Response data from a bootstrap or symbol-switch fetch.
#[derive(Debug, Clone)]
pub struct IpcPayload {
    pub status: DaemonStatus,
    pub watchlist: WatchlistView,
    pub selected_symbol: Security,
    pub symbol_resp: Box<IpcResponse>,
    pub order_book_resp: Box<IpcResponse>,
    pub ticker_resp: Box<IpcResponse>,
    pub candles_resp: Box<IpcResponse>,
    pub timeline_resp: Box<IpcResponse>,
}

// ---------------------------------------------------------------------------
// Low-level IPC helper
// ---------------------------------------------------------------------------

/// Lazily-initialized tokio runtime for one-shot IPC calls.
static IPC_RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// Run a closure with the IPC tokio runtime context.
pub fn with_ipc_runtime<T>(f: impl FnOnce(&tokio::runtime::Runtime) -> T) -> T {
    f(ensure_ipc_runtime())
}

fn ensure_ipc_runtime() -> &'static tokio::runtime::Runtime {
    IPC_RT
        .get_or_init(|| tokio::runtime::Runtime::new().expect("failed to create IPC tokio runtime"))
}

/// Open a Unix socket, send an IPC request, and read the response.
/// Connection is closed after the exchange.
pub async fn send_recv(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, String> {
    if tokio::runtime::Handle::try_current().is_ok() {
        send_recv_inner(socket_path, codec, request).await
    } else {
        ensure_ipc_runtime().block_on(send_recv_inner(socket_path, codec, request))
    }
}

async fn send_recv_inner(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, String> {
    use tokio::net::UnixStream;

    let stream = UnixStream::connect(socket_path)
        .await
        .map_err(|err| format!("cannot connect to daemon at {socket_path}: {err}."))?;
    let (mut reader, mut writer) = stream.into_split();

    let bytes = codec
        .encode(&IpcMessage::Request(request))
        .map_err(|e| format!("encode error: {e}"))?;
    write_framed_message(&mut writer, &bytes)
        .await
        .map_err(|e| format!("write error: {e}"))?;

    let bytes = read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN)
        .await
        .map_err(|e| format!("read error: {e}"))?;

    match codec
        .decode(&bytes)
        .map_err(|e| format!("decode error: {e}"))?
    {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(format!("unexpected request: {request:?}")),
        IpcMessage::Event(_) => Err("unexpected event message; only Requests are expected".into()),
    }
}

// ---------------------------------------------------------------------------
// Sub-operations
// ---------------------------------------------------------------------------

pub fn display_feed_set(period: KlinePeriod) -> Vec<MarketDataFeed> {
    vec![
        MarketDataFeed::BasicQuote,
        MarketDataFeed::OrderBook,
        MarketDataFeed::Ticker,
        MarketDataFeed::Kline { period },
        MarketDataFeed::Timeline,
    ]
}

pub async fn get_status(socket_path: &str, codec: &JsonIpcCodec) -> Result<DaemonStatus, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetStatus {
            request_id: Some(1),
        },
    )
    .await
    .map_err(|e| format!("GetStatus failed: {e}"))?;
    match resp {
        IpcResponse::Status { status, .. } => Ok(status),
        other => Err(format!("unexpected status response: {other:?}")),
    }
}

pub async fn get_watchlist_view(
    socket_path: &str,
    codec: &JsonIpcCodec,
) -> Result<WatchlistView, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(2),
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistView failed: {e}"))?;
    match resp {
        IpcResponse::WatchlistView { view, .. } => Ok(view),
        other => Err(format!("unexpected watchlist response: {other:?}")),
    }
}

pub async fn get_watchlist_groups(
    socket_path: &str,
    codec: &JsonIpcCodec,
) -> Result<WatchlistGroupsView, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetWatchlistGroups {
            request_id: Some(3),
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistGroups failed: {e}"))?;
    match resp {
        IpcResponse::WatchlistGroupsResult { view, .. } => Ok(view),
        other => Err(format!("unexpected watchlist groups response: {other:?}")),
    }
}

pub async fn ensure_feeds(
    socket_path: &str,
    codec: &JsonIpcCodec,
    symbol: &Security,
    kline_period: KlinePeriod,
) -> Result<(), String> {
    let feeds = display_feed_set(kline_period);
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::EnsureSymbolFeeds {
            request_id: Some(10),
            symbol: symbol.clone(),
            feeds,
        },
    )
    .await
    .map_err(|e| format!("EnsureSymbolFeeds failed: {e}"))?;
    match resp {
        IpcResponse::SymbolFeedsAck { .. } => Ok(()),
        other => Err(format!("unexpected ensure_feeds response: {other:?}")),
    }
}

pub async fn fetch_views(
    socket_path: &str,
    codec: &JsonIpcCodec,
    symbol: &Security,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<
    (
        Box<IpcResponse>,
        Box<IpcResponse>,
        Box<IpcResponse>,
        Box<IpcResponse>,
        Box<IpcResponse>,
    ),
    String,
> {
    let sym_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetSymbolView {
            request_id: Some(20),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetSymbolView failed: {e}"))?;

    let ob_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetOrderBookView {
            request_id: Some(21),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetOrderBookView failed: {e}"))?;

    let ticker_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetTickerView {
            request_id: Some(22),
            symbol: symbol.clone(),
            limit: ticker_limit,
        },
    )
    .await
    .map_err(|e| format!("GetTickerView failed: {e}"))?;

    let candles_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetCandlesView {
            request_id: Some(23),
            symbol: symbol.clone(),
            period: kline_period,
            limit: candle_limit,
        },
    )
    .await
    .map_err(|e| format!("GetCandlesView failed: {e}"))?;

    let timeline_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetTimelineView {
            request_id: Some(24),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetTimelineView failed: {e}"))?;

    Ok((
        Box::new(sym_resp),
        Box::new(ob_resp),
        Box::new(ticker_resp),
        Box::new(candles_resp),
        Box::new(timeline_resp),
    ))
}

// ---------------------------------------------------------------------------
// Custom group helpers (server-backed add/delete)
// ---------------------------------------------------------------------------

/// List all custom groups available on the server.
pub async fn list_custom_groups(
    socket_path: &str,
) -> Result<Vec<crate::api::WatchlistGroup>, String> {
    let codec = JsonIpcCodec;
    let resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::ListCustomGroups {
            request_id: Some(60),
            force_refresh: Some(true),
        },
    )
    .await
    .map_err(|e| format!("ListCustomGroups failed: {e}"))?;
    match resp {
        IpcResponse::CustomGroups { groups, .. } => Ok(groups),
        IpcResponse::CustomGroupError { message, .. } => Err(message),
        other => Err(format!("unexpected ListCustomGroups response: {other:?}")),
    }
}

/// Add symbols to a custom group on the server.
/// Returns the mutation result indicating what was added/changed/missing.
pub async fn add_symbols_to_custom_group(
    socket_path: &str,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<crate::api::CustomGroupMutationResult, String> {
    let codec = JsonIpcCodec;
    let resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::AddSymbolsToCustomGroup {
            request_id: Some(61),
            group_name: group_name.to_string(),
            securities: symbols,
        },
    )
    .await
    .map_err(|e| format!("AddSymbolsToCustomGroup failed: {e}"))?;
    match resp {
        IpcResponse::CustomGroupMutation { result, .. } => Ok(result),
        IpcResponse::CustomGroupError { message, .. } => Err(message),
        IpcResponse::WatchlistError { message, .. } => Err(message),
        other => Err(format!(
            "unexpected AddSymbolsToCustomGroup response: {other:?}"
        )),
    }
}

/// Remove symbols from a custom group on the server.
/// Returns the mutation result indicating what was removed/changed/missing.
pub async fn remove_symbols_from_custom_group(
    socket_path: &str,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<crate::api::CustomGroupMutationResult, String> {
    let codec = JsonIpcCodec;
    let resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id: Some(62),
            group_name: group_name.to_string(),
            securities: symbols,
        },
    )
    .await
    .map_err(|e| format!("RemoveSymbolsFromCustomGroup failed: {e}"))?;
    match resp {
        IpcResponse::CustomGroupMutation { result, .. } => Ok(result),
        IpcResponse::CustomGroupError { message, .. } => Err(message),
        IpcResponse::WatchlistError { message, .. } => Err(message),
        other => Err(format!(
            "unexpected RemoveSymbolsFromCustomGroup response: {other:?}"
        )),
    }
}

/// Get a snapshot (realtime quote) for a security.
pub async fn get_snapshot(socket_path: &str, symbol: &Security) -> Result<IpcResponse, String> {
    let codec = JsonIpcCodec;
    send_recv(
        socket_path,
        &codec,
        IpcRequest::GetSnapshot {
            request_id: Some(30),
            securities: vec![symbol.clone()],
            sub_types: vec![crate::SubType::Basic],
        },
    )
    .await
}

/// Get a candles view for a security with a specific period and limit.
pub async fn get_candles_view(
    socket_path: &str,
    symbol: &Security,
    period: KlinePeriod,
    limit: usize,
) -> Result<IpcResponse, String> {
    let codec = JsonIpcCodec;
    send_recv(
        socket_path,
        &codec,
        IpcRequest::GetCandlesView {
            request_id: Some(31),
            symbol: symbol.clone(),
            period,
            limit,
        },
    )
    .await
}

/// Remove a symbol from a server custom group, then refresh and return the
/// updated watchlist view.
pub async fn remove_symbol_and_refresh_watchlist(
    socket_path: &str,
    group_name: &str,
    symbol: &Security,
) -> Result<WatchlistView, String> {
    let codec = JsonIpcCodec;

    let remove_result =
        remove_symbols_from_custom_group(socket_path, group_name, vec![symbol.clone()]).await?;

    use crate::api::CustomGroupMutationStatus;
    match remove_result.status {
        CustomGroupMutationStatus::Failed => {
            let msg = remove_result
                .warnings
                .first()
                .map(|w| w.message.as_str())
                .unwrap_or("Remove from custom group failed");
            return Err(msg.to_string());
        }
        CustomGroupMutationStatus::PartialFailure => {
            let msg = remove_result
                .warnings
                .first()
                .map(|w| w.message.as_str())
                .unwrap_or("Partial failure removing from custom group");
            return Err(msg.to_string());
        }
        CustomGroupMutationStatus::NoOp | CustomGroupMutationStatus::Complete => {}
    }

    let watchlist = get_watchlist_view(socket_path, &codec).await?;
    Ok(watchlist)
}

/// Fetch all data from the daemon: status, watchlist, ensure feeds for first symbol.
pub async fn fetch_all_data(
    socket_path: &str,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<Box<IpcPayload>, String> {
    let codec = JsonIpcCodec;

    let status = get_status(socket_path, &codec).await?;
    let watchlist = get_watchlist_view(socket_path, &codec).await?;
    let symbol = match crate::api::helpers::first_watchlist_symbol(&watchlist) {
        Some(s) => s,
        None => {
            return Ok(Box::new(IpcPayload {
                status,
                watchlist,
                selected_symbol: Security::new(crate::Market::Us, ""),
                symbol_resp: Box::new(IpcResponse::MarketDataViewError {
                    request_id: None,
                    message: "empty watchlist".to_string(),
                }),
                order_book_resp: Box::new(IpcResponse::MarketDataViewError {
                    request_id: None,
                    message: "empty watchlist".to_string(),
                }),
                ticker_resp: Box::new(IpcResponse::MarketDataViewError {
                    request_id: None,
                    message: "empty watchlist".to_string(),
                }),
                candles_resp: Box::new(IpcResponse::MarketDataViewError {
                    request_id: None,
                    message: "empty watchlist".to_string(),
                }),
                timeline_resp: Box::new(IpcResponse::MarketDataViewError {
                    request_id: None,
                    message: "empty watchlist".to_string(),
                }),
            }));
        }
    };

    ensure_feeds(socket_path, &codec, &symbol, kline_period).await?;

    let payload = fetch_views(
        socket_path,
        &codec,
        &symbol,
        kline_period,
        ticker_limit,
        candle_limit,
    )
    .await?;

    Ok(Box::new(IpcPayload {
        status,
        watchlist,
        selected_symbol: symbol,
        symbol_resp: payload.0,
        order_book_resp: payload.1,
        ticker_resp: payload.2,
        candles_resp: payload.3,
        timeline_resp: payload.4,
    }))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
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
                        stats: crate::daemon::DaemonStats::default(),
                        subscriber_count: 0,
                        subscription_count: 0,
                        pending_unsubscribe_count: 0,
                        basic_quote_policy: crate::BasicQuotePolicyStats::default(),
                        order_book_policy: crate::OrderBookPolicyStats::default(),
                        ticker_policy: crate::TickerPolicyStats::default(),
                        kline_policy: crate::KlinePolicyStats::default(),
                        timeline_policy: crate::TimelinePolicyStats::default(),
                        startup_feed: crate::daemon::service::StartupFeedStatus::NotRun,
                        diagnostics: crate::daemon::DaemonDiagnosticsStatus {
                            startup_feed_force_fail: false,
                        },
                        last_refresh: crate::daemon::service::RefreshStatus::NotRun,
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
        let result = with_ipc_runtime(|rt| {
            rt.block_on(list_custom_groups("/tmp/nonexistent-test-socket-list"))
        });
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
}
