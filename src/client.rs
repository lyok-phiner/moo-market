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
    read_framed_message, read_framed_message_checked, write_framed_message,
    write_framed_message_typed, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
};
use crate::DaemonHello;

use crate::{
    IpcMessage, IpcRequest, IpcResponse, KlinePeriod, MarketDataFeed, Security, WatchlistView,
};
use moo_daemon_models::DaemonStatus;

#[path = "client_watchlist.rs"]
mod client_watchlist;
pub use client_watchlist::*;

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

/// Typed variant of [`send_recv`] that preserves the IPC failure stage and
/// `io::ErrorKind` instead of flattening errors to strings.
pub async fn send_recv_typed(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, crate::IpcTransportError> {
    use crate::ipc::transport_error::{IpcStage, IpcTransportError};
    use tokio::net::UnixStream;

    let stream = UnixStream::connect(socket_path)
        .await
        .map_err(|e| IpcTransportError::from_io(IpcStage::Connect, e))?;
    let (mut reader, mut writer) = stream.into_split();

    let bytes =
        codec
            .encode(&IpcMessage::Request(request))
            .map_err(|e| IpcTransportError::Codec {
                stage: IpcStage::Encode,
                message: e.to_string(),
            })?;
    write_framed_message_typed(&mut writer, &bytes)
        .await
        .map_err(|e| IpcTransportError::from_io(IpcStage::Write, e))?;

    let bytes = read_framed_message_checked(&mut reader, DEFAULT_MAX_FRAME_LEN)
        .await
        .map_err(|e| match e {
            crate::ipc::IpcFrameReadError::Disconnected(_) => IpcTransportError::UnexpectedEof {
                stage: IpcStage::Read,
            },
            crate::ipc::IpcFrameReadError::Malformed(moo_err) => IpcTransportError::Codec {
                stage: IpcStage::Read,
                message: moo_err.to_string(),
            },
        })?;

    match codec.decode(&bytes).map_err(|e| IpcTransportError::Codec {
        stage: IpcStage::Decode,
        message: e.to_string(),
    })? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(req) => Err(IpcTransportError::UnexpectedResponse {
            detail: format!("unexpected request: {req:?}"),
        }),
        IpcMessage::Event(_) => Err(IpcTransportError::UnexpectedResponse {
            detail: "unexpected event message".into(),
        }),
    }
}

async fn send_recv_inner(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, String> {
    use tokio::net::UnixStream;

    let timer = crate::performance::Timer::start(crate::performance::Metric::IpcRoundTrip);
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

    let result = match codec
        .decode(&bytes)
        .map_err(|e| format!("decode error: {e}"))?
    {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(format!("unexpected request: {request:?}")),
        IpcMessage::Event(_) => Err("unexpected event message; only Requests are expected".into()),
    };
    timer.finish();
    result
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

pub async fn get_daemon_hello(
    socket_path: &str,
    codec: &JsonIpcCodec,
) -> Result<DaemonHello, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetDaemonHello {
            request_id: Some(0x51_11),
        },
    )
    .await
    .map_err(|e| format!("GetDaemonHello failed: {e}"))?;
    match resp {
        IpcResponse::DaemonHello { hello, .. } => Ok(hello),
        other => Err(format!("unexpected daemon hello response: {other:?}")),
    }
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
pub async fn ensure_canonical_completed_series(
    socket_path: &str,
    symbol: &Security,
) -> Result<moo_domain::CanonicalCompletedSeries, String> {
    let codec = JsonIpcCodec;
    let _ = send_recv(
        socket_path,
        &codec,
        IpcRequest::WatchTimeline {
            request_id: Some(32),
            symbol: symbol.clone(),
        },
    )
    .await?;
    for _ in 0..30 {
        let response = send_recv(
            socket_path,
            &codec,
            IpcRequest::GetCanonicalCompletedSeries {
                request_id: Some(33),
                symbol: symbol.clone(),
            },
        )
        .await?;
        if let IpcResponse::CanonicalCompletedSeries { series, .. } = response {
            if !series.bars.is_empty() {
                return Ok(series);
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    Err("CanonicalHydrationTimeout".into())
}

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
#[path = "client_tests.rs"]
mod tests;
