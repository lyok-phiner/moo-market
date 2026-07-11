use std::sync::Arc;

use tokio::sync::mpsc;

use crate::{
    api::{BasicQuote, GetCandlesResult, GetTickerResult, GetTimelineResult, OrderBookSnapshot},
    daemon::{
        fanout::{run_push_router, spawn_feed_listener, FanoutState},
        view::{candles_view, order_book_view, symbol_view, ticker_view, timeline_view},
    },
    IpcEvent, MarketDataFeed, SubType,
};

use crate::opend::{
    QOT_UPDATE_KL_PROTO_ID, QOT_UPDATE_ORDER_BOOK_PROTO_ID, QOT_UPDATE_RT_PROTO_ID,
    QOT_UPDATE_TICKER_PROTO_ID,
};

use super::{DaemonEvent, DaemonService, Inner};

impl DaemonService {
    pub fn start_push_router(&self) {
        let client = Arc::clone(&self.client);
        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            {
                let mut inner = inner.lock().await;
                if inner.push_router_started {
                    tracing::debug!("daemon push router already started");
                    return;
                }
                inner.push_router_started = true;
            }
            let stream = client.subscribe_push_stream();
            // Spawn per-feed push listeners using the shared packet broadcast
            for (name, proto_id) in &[
                ("OrderBook", QOT_UPDATE_ORDER_BOOK_PROTO_ID),
                ("Ticker", QOT_UPDATE_TICKER_PROTO_ID),
                ("Kline", QOT_UPDATE_KL_PROTO_ID),
                ("Timeline", QOT_UPDATE_RT_PROTO_ID),
            ] {
                let rx = stream.subscribe_packets();
                let st = Arc::clone(&inner);
                spawn_feed_listener(rx, st, name, *proto_id);
            }
            run_push_router(stream, inner).await;
        });
    }
}

impl FanoutState for Inner {
    fn route_timeline(&mut self, result: GetTimelineResult) {
        let security = result.security.clone();
        self.timeline_cache.insert(security.clone(), result);

        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline)
        {
            let tl_view = timeline_view(security.clone(), self.timeline_cache.get(&security), true);
            let _ = self
                .event_broadcast
                .send(IpcEvent::TimelineViewUpdated(tl_view));
        }
    }

    fn route_kline(&mut self, result: GetCandlesResult) {
        let key = (result.security.clone(), result.period);
        self.candles_cache.insert(key.clone(), result);

        if self
            .feed_leases
            .has_active_lease(&key.0, &MarketDataFeed::Kline { period: key.1 })
        {
            let cv = candles_view(
                key.0.clone(),
                key.1,
                self.candles_cache.get(&key),
                true,
                1000,
            );
            let _ = self.event_broadcast.send(IpcEvent::CandlesViewUpdated(cv));
        }
    }

    fn route_ticker(&mut self, result: GetTickerResult) {
        let security = result.security.clone();
        self.ticker_cache.insert(security.clone(), result);

        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Ticker)
        {
            let tk_view = ticker_view(
                security.clone(),
                self.ticker_cache.get(&security),
                true,
                500,
            );
            let _ = self
                .event_broadcast
                .send(IpcEvent::TickerViewUpdated(tk_view));
        }
    }

    fn route_order_book(&mut self, snapshot: OrderBookSnapshot) {
        let security = snapshot.symbol.clone();
        self.order_books.insert(security.clone(), snapshot);

        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::OrderBook)
        {
            let ob_view = order_book_view(
                security.clone(),
                self.order_books.get(&security).cloned(),
                true,
            );
            let _ = self
                .event_broadcast
                .send(IpcEvent::OrderBookViewUpdated(ob_view));
        }
    }

    fn route_basic_quote(&mut self, quote: BasicQuote) -> Vec<mpsc::Sender<DaemonEvent>> {
        let security = quote.security.clone();
        tracing::debug!(
            symbol = %crate::api::helpers::format_symbol(&security),
            "BasicQuote push received"
        );
        self.snapshots.update(quote);
        tracing::debug!(
            symbol = %crate::api::helpers::format_symbol(&security),
            cache_hit = self.snapshots.get(&security).is_some(),
            "BasicQuote cache updated"
        );

        // Emit IpcEvent::SymbolViewUpdated for symbols with active BasicQuote GUI lease
        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::BasicQuote)
        {
            let view = symbol_view(
                security.clone(),
                self.snapshots.get(&security).cloned(),
                self.order_books.contains_key(&security),
                self.ticker_cache.contains_key(&security),
                self.timeline_cache.contains_key(&security),
                |feed| self.feed_leases.has_active_lease(&security, feed),
            );
            let receiver_count = self.event_broadcast.send(IpcEvent::SymbolViewUpdated(view));
            tracing::debug!(
                symbol = %crate::api::helpers::format_symbol(&security),
                receiver_count = receiver_count.unwrap_or(0),
                "SymbolViewUpdated emitted"
            );
        }

        self.table
            .subscribers_for(&security, SubType::Basic)
            .into_iter()
            .filter_map(|id| self.subscriber_senders.get(&id).cloned())
            .collect()
    }
}
