use std::sync::Arc;

use tokio::sync::mpsc;

use crate::{
    api::{
        BasicQuote, GetCandlesResult, GetTickerResult, GetTimelineResult, KlinePeriod,
        OrderBookSnapshot,
    },
    daemon::{
        fanout::{run_push_router, spawn_feed_listener, FanoutState},
        view::{candles_view, order_book_view, symbol_view, ticker_view},
    },
    MarketDataFeed, SubType, TimelineUpdateResult,
};
use moo_daemon_models::IpcEvent;

use crate::opend::{
    QOT_UPDATE_KL_PROTO_ID, QOT_UPDATE_ORDER_BOOK_PROTO_ID, QOT_UPDATE_RT_PROTO_ID,
    QOT_UPDATE_TICKER_PROTO_ID,
};

use super::{DaemonEvent, DaemonService, Inner};

pub struct PushRouters {
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl PushRouters {
    pub async fn stop(mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
            let _ = task.await;
        }
    }
}

impl Drop for PushRouters {
    fn drop(&mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
        }
    }
}

impl DaemonService {
    /// Establish every supported push receiver before returning readiness.
    /// OpenD subscriptions may trigger immediate first-push packets, so callers
    /// must await this method before sending any subscription request.
    pub async fn start_push_routers(&self) -> Option<PushRouters> {
        {
            let mut inner = self.inner.lock().await;
            if inner.push_router_started {
                tracing::debug!("daemon push routers already started");
                return None;
            }
            inner.push_router_started = true;
        }

        // Receiver creation is synchronous. All receivers are registered on the
        // transport broadcast before any router task is spawned or readiness is returned.
        let stream = self.client.subscribe_push_stream();
        let mut tasks = Vec::new();
        for (name, proto_id) in &[
            ("OrderBook", QOT_UPDATE_ORDER_BOOK_PROTO_ID),
            ("Ticker", QOT_UPDATE_TICKER_PROTO_ID),
            ("Kline", QOT_UPDATE_KL_PROTO_ID),
            ("Timeline", QOT_UPDATE_RT_PROTO_ID),
        ] {
            let rx = stream.subscribe_packets();
            tasks.push(spawn_feed_listener(
                rx,
                Arc::clone(&self.inner),
                name,
                *proto_id,
            ));
        }
        tasks.push(tokio::spawn(run_push_router(
            stream,
            Arc::clone(&self.inner),
        )));
        tracing::info!(router_task_count = tasks.len(), "OpenD push routers ready");
        Some(PushRouters { tasks })
    }
}

impl FanoutState for Inner {
    fn route_timeline(&mut self, result: GetTimelineResult) {
        let security = result.security.clone();
        let has_lease = self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline);
        tracing::info!(
            target: "timeline_refresh",
            stage = "TIMELINE_ROUTE_DECISION",
            symbol = %crate::api::helpers::format_symbol(&security),
            candidate_keys = ?self.timeline_repository.keys().filter(|key| key.symbol == security).collect::<Vec<_>>(),
            active_lease = has_lease,
            "TIMELINE_REFRESH_TRACE"
        );
        let generation = self.timeline_generation;
        let key = if let Some(session) = result.session.as_ref() {
            crate::TimelineDatasetKey {
                symbol: security.clone(),
                requested_trading_date: session.market_date.clone(),
                interval: crate::TimelineInterval::OneMinute,
                session_scope: crate::TimelineSessionScope::Regular,
            }
        } else if let Some(key) = self.timeline_repository.key_for_symbol(&security) {
            key
        } else {
            return;
        };
        if !self.timeline_repository.contains_key(&key) {
            tracing::info!(target: "timeline_refresh", stage = "TIMELINE_ROUTE_DECISION", route_outcome = "NoRepositoryEntry", selected_key = ?key, "TIMELINE_REFRESH_TRACE");
            return;
        }
        tracing::info!(target: "timeline_refresh", stage = "TIMELINE_ROUTE_DECISION", route_outcome = "Selected", selected_key = ?key, "TIMELINE_REFRESH_TRACE");
        let before = self.timeline_repository.snapshot(&key);
        let mut service = std::mem::take(&mut self.timeline_service);
        let result = service.apply_incremental(
            &mut self.timeline_repository,
            &key,
            generation,
            result.session.clone(),
            result.points,
        );
        self.timeline_service = service;
        tracing::info!(target: "timeline_refresh", stage = "TIMELINE_INCREMENTAL_APPLY", selected_key = ?key, apply_result = ?result, generation_before = ?before.as_ref().map(|snapshot| snapshot.generation), revision_before = ?before.as_ref().map(|snapshot| snapshot.revision), point_count_before = ?before.as_ref().map(|snapshot| snapshot.points.len()), "TIMELINE_REFRESH_TRACE");
        if !matches!(result, Ok(TimelineUpdateResult::Applied)) {
            return;
        }
        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline)
        {
            if let Some(snapshot) = self.timeline_repository.snapshot(&key) {
                let latest = snapshot.points.last();
                crate::timeline_handoff_trace::refresh(
                    "DAEMON_TIMELINE_PUBLISH",
                    "TimelineReplacementByKey",
                    &key,
                    snapshot.generation,
                    Some(snapshot.revision),
                    snapshot.points.len(),
                    latest.map(|point| point.time.as_str()),
                    latest.map(|point| point.price.as_str()),
                    &[
                        ("published", "true".into()),
                        (
                            "subscriber_count",
                            self.event_broadcast.receiver_count().to_string(),
                        ),
                        ("legacy_event_emitted", "true".into()),
                        ("keyed_event_emitted", "true".into()),
                    ],
                );
                let _ = self
                    .event_broadcast
                    .send(IpcEvent::TimelineReplacement(snapshot.clone()));
                let _ = self
                    .event_broadcast
                    .send(IpcEvent::TimelineReplacementByKey(
                        crate::TimelineKeySnapshot {
                            key: key.clone(),
                            snapshot,
                        },
                    ));
            }
        }
    }

    fn route_kline(&mut self, result: GetCandlesResult) {
        let key = (result.security.clone(), result.period);
        self.candles_cache.insert(key.clone(), result.clone());
        super::service_resident_session_cache::mirror_k1m(self, &result);

        if result.period == KlinePeriod::Min1 {
            for candle in &result.candles {
                if let Some(normalized) = crate::daemon::kline_cache::normalize_candle(
                    &result.security,
                    KlinePeriod::Min1,
                    candle,
                    result.update_time.clone(),
                ) {
                    self.kline_cache.upsert(
                        result.security.clone(),
                        KlinePeriod::Min1,
                        normalized.clone(),
                    );
                }
            }
        }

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
        self.snapshots.update(quote.clone());
        super::service_resident_session_cache::mirror_quote(self, &quote);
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
                self.timeline_repository.has_ready_for_symbol(&security),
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
