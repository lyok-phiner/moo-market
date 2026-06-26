//! GUI IPC client helpers for one-shot request/response data fetching.
//!
//! This module contains:
//! - `send_recv`: low-level IPC send/receive helper
//! - `fetch_all_data`: full bootstrap data fetch
//! - `switch_symbol`: selected-symbol switch data fetch
//! - Sub-operation helpers (status, watchlist, feeds, views)
//! - `IpcPayload`: bootstrap response data
//! - Dashboard/build helpers
//!
//! It does NOT access OpenD, daemon internals, or subscribe to live events.
//! Use the canonical event reader in `moo-gui.rs` for live updates.
//!
//! These are one-shot request/response calls only. Live updates use the
//! canonical long-lived IPC event stream (event reader in moo-gui.rs).

use std::sync::OnceLock;

use crate::gui::{
    format_symbol, GuiBasicQuotePolicySummary, GuiCandlesStore, GuiDashboardData,
    GuiEventDiagnostics, GuiFeedSummary, GuiKlinePolicySummary, GuiOrderBookPolicySummary,
    GuiOrderBookStore, GuiQuoteStore, GuiStatusSummary, GuiTickerPolicySummary, GuiTickerStore,
    GuiTimelinePolicySummary, GuiTimelineStore, GuiWatchlistSummary,
};
use crate::ipc::{
    read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
};
use crate::{
    DaemonStatus, IpcMessage, IpcRequest, IpcResponse, KlinePeriod, MarketDataFeed, Security,
    WatchlistView,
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
/// Required because iced's Task::perform may run on a thread pool
/// without a tokio runtime context.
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
    // If we're already inside a tokio runtime (e.g., from with_ipc_runtime or tokio::test),
    // just await directly. Otherwise use the dedicated IPC runtime to handle the
    // case where iced's thread pool runs us without tokio context.
    if tokio::runtime::Handle::try_current().is_ok() {
        send_recv_inner(socket_path, codec, request).await
    } else {
        ensure_ipc_runtime().block_on(send_recv_inner(socket_path, codec, request))
    }
}

/// Inner implementation of send_recv that assumes a tokio runtime context.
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
// Bootstrap
// ---------------------------------------------------------------------------

/// Full initial load: status + watchlist + feeds for the default symbol.
pub async fn fetch_all_data(
    socket_path: &str,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<Box<IpcPayload>, String> {
    let codec = JsonIpcCodec;

    let status = get_status(socket_path, &codec).await?;
    let watchlist = get_watchlist_view(socket_path, &codec).await?;
    let symbol = match crate::gui::first_watchlist_symbol(&watchlist) {
        Some(s) => s,
        None => {
            // Empty watchlist — return payload with no selected symbol.
            // The caller should handle empty-watchlist state.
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

/// Switch from one symbol to another: release old, ensure new, fetch views.
pub async fn switch_symbol(
    socket_path: &str,
    old_symbol: Option<&Security>,
    new_symbol: &Security,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<Box<IpcPayload>, String> {
    let codec = JsonIpcCodec;

    if let Some(old) = old_symbol {
        let _ = send_recv(
            socket_path,
            &codec,
            IpcRequest::ReleaseSymbolFeeds {
                request_id: Some(40),
                symbol: old.clone(),
                feeds: display_feed_set(kline_period),
            },
        )
        .await;
    }

    ensure_feeds(socket_path, &codec, new_symbol, kline_period).await?;
    let watchlist = get_watchlist_view(socket_path, &codec).await?;
    let status = get_status(socket_path, &codec).await?;

    let payload = fetch_views(
        socket_path,
        &codec,
        new_symbol,
        kline_period,
        ticker_limit,
        candle_limit,
    )
    .await?;

    Ok(Box::new(IpcPayload {
        status,
        watchlist,
        selected_symbol: new_symbol.clone(),
        symbol_resp: payload.0,
        order_book_resp: payload.1,
        ticker_resp: payload.2,
        candles_resp: payload.3,
        timeline_resp: payload.4,
    }))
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
// Add symbol (without releasing old feeds)
// ---------------------------------------------------------------------------

/// Add a new symbol: ensure feeds, fetch views, get updated status/watchlist.
/// Unlike `switch_symbol`, this does NOT release any existing feeds.
pub async fn add_symbol(
    socket_path: &str,
    symbol: &Security,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<Box<IpcPayload>, String> {
    let codec = JsonIpcCodec;

    ensure_feeds(socket_path, &codec, symbol, kline_period).await?;
    let watchlist = get_watchlist_view(socket_path, &codec).await?;
    let status = get_status(socket_path, &codec).await?;

    let payload = fetch_views(
        socket_path,
        &codec,
        symbol,
        kline_period,
        ticker_limit,
        candle_limit,
    )
    .await?;

    Ok(Box::new(IpcPayload {
        status,
        watchlist,
        selected_symbol: symbol.clone(),
        symbol_resp: payload.0,
        order_book_resp: payload.1,
        ticker_resp: payload.2,
        candles_resp: payload.3,
        timeline_resp: payload.4,
    }))
}

// ---------------------------------------------------------------------------
// Dashboard construction
// ---------------------------------------------------------------------------

/// Build a `GuiDashboardData` from an `IpcPayload`.
pub fn build_dashboard(
    payload: &IpcPayload,
    socket_path: &str,
    currently_selected: Option<&Security>,
) -> GuiDashboardData {
    let watchlist =
        GuiWatchlistSummary::from_watchlist_view(&payload.watchlist, currently_selected);
    let selected_symbol = format_symbol(&payload.selected_symbol);
    let feeds = build_feed_summary(payload);

    GuiDashboardData {
        socket_path: socket_path.to_string(),
        status: GuiStatusSummary {
            subscriber_count: payload.status.subscriber_count,
            subscription_count: payload.status.subscription_count,
            pending_unsubscribe_count: payload.status.pending_unsubscribe_count,
        },
        basic_quote_policy: GuiBasicQuotePolicySummary::from(&payload.status.basic_quote_policy),
        order_book_policy: GuiOrderBookPolicySummary::from(&payload.status.order_book_policy),
        ticker_policy: GuiTickerPolicySummary::from(&payload.status.ticker_policy),
        kline_policy: GuiKlinePolicySummary::from(&payload.status.kline_policy),
        timeline_policy: GuiTimelinePolicySummary::from(&payload.status.timeline_policy),
        event_diag: GuiEventDiagnostics::default(),
        quote_store: GuiQuoteStore::default(),
        watchlist,
        selected_symbol,
        selected_security: payload.selected_symbol.clone(),
        feeds,
        order_book_store: GuiOrderBookStore::default(),
        ticker_store: GuiTickerStore::default(),
        candles_store: GuiCandlesStore::default(),
        timeline_store: GuiTimelineStore::default(),
    }
}

pub fn build_feed_summary(payload: &IpcPayload) -> GuiFeedSummary {
    let (quote_status, quote_present) = match &*payload.symbol_resp {
        IpcResponse::SymbolView { view, .. } => (
            format!("{:?}", view.feed_status.basic_quote),
            view.quote.is_some(),
        ),
        _ => ("error".into(), false),
    };

    let (order_book_status, order_book_bids, order_book_asks) = match &*payload.order_book_resp {
        IpcResponse::OrderBookView { view, .. } => (
            format!("{:?}", view.status),
            view.bids.len(),
            view.asks.len(),
        ),
        IpcResponse::MarketDataViewError { message, .. } => (format!("error: {message}"), 0, 0),
        _ => ("error".into(), 0, 0),
    };

    let (ticker_status, ticker_items) = match &*payload.ticker_resp {
        IpcResponse::TickerView { view, .. } => (format!("{:?}", view.status), view.items.len()),
        IpcResponse::MarketDataViewError { message, .. } => (format!("error: {message}"), 0),
        _ => ("error".into(), 0),
    };

    let (candles_status, candles_period, candles_items) = match &*payload.candles_resp {
        IpcResponse::CandlesView { view, .. } => (
            format!("{:?}", view.status),
            format!("{:?}", view.period),
            view.items.len(),
        ),
        IpcResponse::MarketDataViewError { message, .. } => {
            (format!("error: {message}"), "?".into(), 0)
        }
        _ => ("error".into(), "?".into(), 0),
    };

    let (timeline_status, timeline_items) = match &*payload.timeline_resp {
        IpcResponse::TimelineView { view, .. } => (format!("{:?}", view.status), view.items.len()),
        IpcResponse::MarketDataViewError { message, .. } => (format!("error: {message}"), 0),
        _ => ("error".into(), 0),
    };

    GuiFeedSummary {
        quote_status,
        quote_present,
        order_book_status,
        order_book_bids,
        order_book_asks,
        ticker_status,
        ticker_items,
        candles_status,
        candles_period,
        candles_items,
        timeline_status,
        timeline_items,
    }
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

    /// Spawn a fake IPC server that accepts one connection, sends an
    /// EventsSubscribed response, and optionally sends one event or waits.
    /// The server runs on a dedicated tokio runtime.
    fn spawn_fake_ipc_server(socket_path: &str, ready: Arc<AtomicBool>) -> thread::JoinHandle<()> {
        let path = socket_path.to_string();
        thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                // Remove old socket if present
                let _ = std::fs::remove_file(&path);
                let listener = tokio::net::UnixListener::bind(&path).unwrap();
                ready.store(true, Ordering::SeqCst);
                let (mut stream, _) = listener.accept().await.unwrap();
                let (mut reader, mut writer) = stream.split();
                let codec = JsonIpcCodec;
                // Read and discard the request
                let _bytes = read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN)
                    .await
                    .unwrap();
                // Respond with a Status response for any request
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
                    },
                });
                let bytes = codec.encode(&resp).unwrap();
                write_framed_message(&mut writer, &bytes).await.unwrap();
            });
        })
    }

    #[test]
    fn with_ipc_runtime_executes_future_from_non_tokio_context() {
        // This test runs on a plain std::thread without tokio runtime.
        // It verifies with_ipc_runtime can execute a tokio future.
        let result = with_ipc_runtime(|rt| rt.block_on(async { 42 }));
        assert_eq!(result, 42);
    }

    #[test]
    fn with_ipc_runtime_nested_calls_do_not_panic() {
        // Calling with_ipc_runtime multiple times should be safe.
        let r1 = with_ipc_runtime(|rt| rt.block_on(async { "a" }));
        let r2 = with_ipc_runtime(|rt| rt.block_on(async { "b" }));
        assert_eq!(r1, "a");
        assert_eq!(r2, "b");
    }

    #[test]
    fn send_recv_works_via_ipc_runtime() {
        // Regression test for Phase 096 bug:
        // send_recv should work when called via with_ipc_runtime (the path used
        // when calling from iced's thread pool without tokio context).
        let dir = std::env::temp_dir().join(format!("moo-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let socket_path = dir.join("test-ipc.sock");
        let path_str = socket_path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&path_str);

        let ready = Arc::new(AtomicBool::new(false));
        let ready_clone = ready.clone();
        let server = spawn_fake_ipc_server(&path_str, ready_clone);

        // Wait for server to be ready
        while !ready.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(10));
        }

        // Call send_recv via with_ipc_runtime (simulates iced thread pool path)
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
            Ok(IpcResponse::Status { .. }) => {} // expected
            Ok(other) => panic!("unexpected response: {other:?}"),
            Err(e) => panic!("send_recv failed: {e}"),
        }

        server.join().unwrap();
        let _ = std::fs::remove_file(&path_str);
    }

    #[test]
    fn send_recv_returns_error_on_connection_refused() {
        // Calling send_recv with a non-existent socket should return Err, not panic.
        let result = with_ipc_runtime(|rt| {
            rt.block_on(send_recv(
                "/tmp/nonexistent-test-socket-12345",
                &JsonIpcCodec,
                IpcRequest::GetStatus {
                    request_id: Some(1),
                },
            ))
        });
        assert!(
            result.is_err(),
            "expected Err for connection refused, got {:?}",
            result
        );
    }

    #[test]
    fn ensure_ipc_runtime_is_initialized_once() {
        // Ensure the runtime is initialized at least once
        let rt = ensure_ipc_runtime();
        // Calling block_on should work
        let val = rt.block_on(async { 1 + 2 });
        assert_eq!(val, 3);
    }
}
