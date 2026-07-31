use std::{future::Future, pin::Pin, sync::Arc};

use tokio::sync::{mpsc, Mutex};

use crate::{
    api::{BasicQuote, GetCandlesResult, GetTickerResult, GetTimelineResult, OrderBookSnapshot},
    daemon::DaemonEvent,
    opend::{
        decode_kline_push, decode_order_book_push, decode_ticker_push, decode_timeline_push,
        QOT_UPDATE_KL_PROTO_ID, QOT_UPDATE_ORDER_BOOK_PROTO_ID, QOT_UPDATE_RT_PROTO_ID,
        QOT_UPDATE_TICKER_PROTO_ID,
    },
    transport::codec::OpendPacket,
    MooError,
};

// ============================================================================
// FanoutState trait
// ============================================================================

pub(crate) trait FanoutState {
    fn route_basic_quote(&mut self, quote: BasicQuote) -> Vec<mpsc::Sender<DaemonEvent>>;
    fn route_order_book(&mut self, snapshot: OrderBookSnapshot);
    fn route_ticker(&mut self, result: GetTickerResult);
    fn route_kline(&mut self, result: GetCandlesResult);
    fn route_timeline(&mut self, result: GetTimelineResult);
}

// ============================================================================
// Packet broadcast helpers
// ============================================================================

/// Receive one packet from the broadcast, handling errors/lags.
async fn recv_packet(
    rx: &mut tokio::sync::broadcast::Receiver<OpendPacket>,
    name: &'static str,
) -> Option<OpendPacket> {
    loop {
        match rx.recv().await {
            Ok(pkt) => return Some(pkt),
            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                tracing::debug!("{name} push listener stopped: broadcast closed");
                return None;
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                tracing::warn!(count = n, "{name} push listener lagged");
                continue;
            }
        }
    }
}

// ============================================================================
// Per-feed push listeners
// ============================================================================

pub(crate) async fn run_order_book_push_listener(
    mut rx: tokio::sync::broadcast::Receiver<OpendPacket>,
    state: Arc<Mutex<impl FanoutState + Send + 'static>>,
) {
    while let Some(pkt) = recv_packet(&mut rx, "OrderBook").await {
        if pkt.proto_id != QOT_UPDATE_ORDER_BOOK_PROTO_ID {
            continue;
        }
        match decode_order_book_push(&pkt) {
            Ok(snapshot) => state.lock().await.route_order_book(snapshot),
            Err(e) => tracing::warn!(error = %e, "OrderBook push decode"),
        }
    }
}

pub(crate) async fn run_ticker_push_listener(
    mut rx: tokio::sync::broadcast::Receiver<OpendPacket>,
    state: Arc<Mutex<impl FanoutState + Send + 'static>>,
) {
    while let Some(pkt) = recv_packet(&mut rx, "Ticker").await {
        if pkt.proto_id != QOT_UPDATE_TICKER_PROTO_ID {
            continue;
        }
        match decode_ticker_push(&pkt) {
            Ok(result) => state.lock().await.route_ticker(result),
            Err(e) => tracing::warn!(error = %e, "Ticker push decode"),
        }
    }
}

pub(crate) async fn run_kline_push_listener(
    mut rx: tokio::sync::broadcast::Receiver<OpendPacket>,
    state: Arc<Mutex<impl FanoutState + Send + 'static>>,
) {
    while let Some(pkt) = recv_packet(&mut rx, "Kline").await {
        if pkt.proto_id != QOT_UPDATE_KL_PROTO_ID {
            continue;
        }
        match decode_kline_push(&pkt) {
            Ok(result) => state.lock().await.route_kline(result),
            Err(e) => tracing::warn!(error = %e, "Kline push decode"),
        }
    }
}

pub(crate) async fn run_timeline_push_listener(
    mut rx: tokio::sync::broadcast::Receiver<OpendPacket>,
    state: Arc<Mutex<impl FanoutState + Send + 'static>>,
) {
    while let Some(pkt) = recv_packet(&mut rx, "Timeline").await {
        if pkt.proto_id != QOT_UPDATE_RT_PROTO_ID {
            continue;
        }
        crate::timeline_handoff_trace::refresh_enabled().then(|| {
            tracing::info!(
                target: "timeline_refresh",
                stage = "OPEND_UPDATERT_RECEIVE",
                trace_id = format!("opend-{}", pkt.serial_no),
                protocol_id = pkt.proto_id,
                payload_bytes = pkt.body.len(),
                "TIMELINE_REFRESH_TRACE"
            )
        });
        match decode_timeline_push(&pkt) {
            Ok(result) => {
                tracing::info!(
                    target: "timeline_pipeline",
                    stage = "push_decoded",
                    symbol = %crate::api::helpers::format_symbol(&result.security),
                    points = result.points.len(),
                    "TIMELINE_PIPELINE_STAGE"
                );
                state.lock().await.route_timeline(result)
            }
            Err(e) => tracing::warn!(error = %e, "Timeline push decode"),
        }
    }
}

// ============================================================================
// Feed listener starter (simplified startup helper)
// ============================================================================

/// Spawn a per-feed push listener task from the shared packet broadcast.
pub(crate) fn spawn_feed_listener(
    packet_rx: tokio::sync::broadcast::Receiver<OpendPacket>,
    state: std::sync::Arc<tokio::sync::Mutex<impl FanoutState + Send + 'static>>,
    name: &'static str,
    proto_id: u32,
) -> tokio::task::JoinHandle<()> {
    match proto_id {
        QOT_UPDATE_ORDER_BOOK_PROTO_ID => {
            tokio::spawn(run_order_book_push_listener(packet_rx, state))
        }
        QOT_UPDATE_TICKER_PROTO_ID => tokio::spawn(run_ticker_push_listener(packet_rx, state)),
        QOT_UPDATE_KL_PROTO_ID => tokio::spawn(run_kline_push_listener(packet_rx, state)),
        QOT_UPDATE_RT_PROTO_ID => tokio::spawn(run_timeline_push_listener(packet_rx, state)),
        _ => {
            tracing::warn!(proto_id, name, "unknown proto_id for feed listener");
            tokio::spawn(async move {
                let mut rx = packet_rx;
                while rx.recv().await.is_ok() {}
            })
        }
    }
}

// ============================================================================
// BasicQuote push router (original, unchanged)
// ============================================================================

pub(crate) async fn route_quote<S>(state: &Arc<Mutex<S>>, quote: BasicQuote)
where
    S: FanoutState,
{
    let recipients = {
        let mut state = state.lock().await;
        state.route_basic_quote(quote.clone())
    };
    for tx in recipients {
        let _ = tx.send(DaemonEvent::BasicQuote(quote.clone())).await;
    }
}

pub(crate) async fn run_push_router<S, F>(mut recv_next: F, state: Arc<Mutex<S>>)
where
    S: FanoutState + Send + 'static,
    F: AsyncBasicQuoteStream + Send + 'static,
{
    loop {
        match recv_next.recv_basic_quote().await {
            Ok(quote) => route_quote(&state, quote).await,
            Err(err) => {
                tracing::warn!(error = %err, "daemon push router stopped");
                break;
            }
        }
    }
}

pub(crate) trait AsyncBasicQuoteStream {
    fn recv_basic_quote<'a>(
        &'a mut self,
    ) -> Pin<Box<dyn Future<Output = Result<BasicQuote, MooError>> + Send + 'a>>;
}

impl AsyncBasicQuoteStream for crate::BasicQuoteStream {
    fn recv_basic_quote<'a>(
        &'a mut self,
    ) -> Pin<Box<dyn Future<Output = Result<BasicQuote, MooError>> + Send + 'a>> {
        Box::pin(self.recv())
    }
}
