use std::sync::Arc;

use chrono::Datelike;

use tokio::sync::mpsc;

use crate::daemon::{
    fanout::{run_push_router, spawn_feed_listener, FanoutState},
    view::{candles_view, order_book_view, symbol_view, ticker_view},
};
use moo::{
    api::{
        BasicQuote, GetCandlesResult, GetTickerResult, GetTimelineResult, KlinePeriod,
        OrderBookSnapshot,
    },
    MarketDataFeed, SubType, TimelineUpdateResult,
};

use moo_daemon_models::IpcEvent;

use moo::opend::{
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

#[cfg(feature = "integration-test-support")]
pub struct ProductionDaemonTimelineHarness {
    service: std::sync::Arc<super::DaemonService>,
    inner: std::sync::Arc<tokio::sync::Mutex<Inner>>,
}

#[cfg(feature = "integration-test-support")]
impl ProductionDaemonTimelineHarness {
    pub(crate) fn from_service(service: std::sync::Arc<super::DaemonService>) -> Self {
        let inner = std::sync::Arc::clone(&service.inner);
        Self { service, inner }
    }
    pub async fn prepare(
        &self,
        symbol: moo::Security,
        session: String,
    ) -> Result<moo::TimelineDatasetKey, moo::MooError> {
        self.service
            .ensure_symbol_feeds_for(
                moo_subscription_runtime::FeedLeaseOwner::CoreSymbols,
                symbol.clone(),
                vec![moo::MarketDataFeed::Timeline],
            )
            .await?;
        let mut inner = self.inner.lock().await;
        let key = moo::TimelineDatasetKey {
            symbol: symbol.clone(),
            requested_trading_date: session.clone(),
            interval: moo::TimelineInterval::OneMinute,
            session_scope: moo::TimelineSessionScope::Regular,
        };
        inner.timeline_generation = 1;
        let dataset = moo::TimelineDataset {
            key: key.clone(),
            canonical: moo::CanonicalMinuteSeriesMeta::for_timeline(
                &key,
                moo::CanonicalSessionState::Live,
                1,
                None,
                "p085",
                1,
            ),
            bars: Vec::new(),
            forming_bar: None,
            represented_trading_date: Some(session.clone()),
            session: Some(moo::MarketSessionMetadata {
                market_date: session,
                session_open: "09:30:00".into(),
                session_close: "16:00:00".into(),
                session_minutes: 390,
                timezone: "America/New_York".into(),
                previous_close: None,
            }),
            generation: 1,
            revision: 1,
            completed_revision: 1,
            live_revision: 0,
            source: moo::TimelineDatasetSource::CurrentGetRtWithUpdates,
            acquisition_state: moo::TimelineAcquisitionState::Ready,
            points: Vec::new(),
            first_timestamp: None,
            last_timestamp: None,
        };
        let session_meta = dataset.session.clone();
        inner
            .timeline_repository
            .store(dataset)
            .expect("support dataset");
        drop(inner);
        self.service
            .update_timeline_snapshot(moo::GetTimelineResult {
                security: symbol,
                points: Vec::new(),
                update_time: None,
                freshness: None,
                session: session_meta,
            })
            .await;
        Ok(key)
    }
    pub async fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<moo::IpcEvent> {
        self.inner.lock().await.event_broadcast.subscribe()
    }
    pub async fn inject_decoded_timeline(&self, result: GetTimelineResult) {
        let mut inner = self.inner.lock().await;
        <Inner as FanoutState>::route_timeline(&mut *inner, result);
    }
    pub async fn key(&self) -> Option<moo::TimelineDatasetKey> {
        self.inner
            .lock()
            .await
            .timeline_repository
            .keys()
            .next()
            .cloned()
    }
    pub async fn live_revision(&self, key: &moo::TimelineDatasetKey) -> Option<u64> {
        self.inner
            .lock()
            .await
            .timeline_repository
            .get(key)
            .map(|dataset| dataset.live_revision)
    }
    pub async fn snapshot(&self, key: &moo::TimelineDatasetKey) -> Option<moo::TimelineSnapshot> {
        self.inner.lock().await.timeline_repository.snapshot(key)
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
            symbol = %moo::api::helpers::format_symbol(&security),
            candidate_keys = ?self.timeline_repository.keys().filter(|key| key.symbol == security).collect::<Vec<_>>(),
            active_lease = has_lease,
            "TIMELINE_REFRESH_TRACE"
        );
        let generation = self.timeline_generation;
        let key = if let Some(session) = result.session.as_ref() {
            moo::TimelineDatasetKey {
                symbol: security.clone(),
                requested_trading_date: session.market_date.clone(),
                interval: moo::TimelineInterval::OneMinute,
                session_scope: moo::TimelineSessionScope::Regular,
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
        let mut forming_changed = false;
        if let Some(point) = result.points.last() {
            if let (Ok(price), Some(session)) =
                (point.price.parse::<f64>(), result.session.as_ref())
            {
                let minute_identity = point.time.chars().take(16).collect::<String>();
                let update_ts =
                    moo_domain::UtcMillis::from_unix_millis(chrono::Utc::now().timestamp_millis());
                let volume = point.volume.unwrap_or_default().max(0) as u64;
                let before_live = self
                    .timeline_repository
                    .get(&key)
                    .map(|dataset| dataset.live_revision);
                let update_result = self.timeline_repository.apply_forming_update(
                    &key,
                    generation,
                    minute_identity,
                    price,
                    volume,
                    update_ts,
                );
                forming_changed = update_result.is_ok()
                    && self
                        .timeline_repository
                        .get(&key)
                        .map(|dataset| dataset.live_revision)
                        != before_live;
                if let Some(forming) = self.timeline_repository.forming_bar(&key) {
                    tracing::info!(target: "p073_acceptance", symbol = %moo::api::helpers::format_symbol(&security), session = %session.market_date, minute = %forming.minute_identity, close = forming.close, volume = forming.volume, completed_revision = before.as_ref().and_then(|s| s.canonical.as_ref()).map(|m| m.revision.completed_revision), live_revision = self.timeline_repository.get(&key).map(|d| d.live_revision), "P074_DAEMON_FORMING");
                }
            }
        }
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
        if !matches!(result, Ok(TimelineUpdateResult::Applied)) && !forming_changed {
            return;
        }
        if forming_changed
            || self
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::Timeline)
        {
            if let Some(snapshot) = self.timeline_repository.snapshot(&key) {
                let latest = snapshot.points.last();
                moo::timeline_handoff_trace::refresh(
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
                        moo::TimelineKeySnapshot {
                            key: key.clone(),
                            snapshot: snapshot.clone(),
                        },
                    ));
                if forming_changed {
                    tracing::info!(target: "p077_acceptance", symbol = %moo::api::helpers::format_symbol(&security), session = %key.requested_trading_date, forming_minute = ?snapshot.forming_bar.as_ref().map(|bar| bar.minute_identity.clone()), completed_revision = snapshot.completed_revision, live_revision = snapshot.live_revision, "P077_DAEMON_FORMING");
                }
            }
        }
    }

    fn route_kline(&mut self, result: GetCandlesResult) {
        let key = (result.security.clone(), result.period);
        self.candles_cache.insert(key.clone(), result.clone());
        self.market_data.mirror_k1m(&result);

        let mut blank_minutes = Vec::new();
        let is_chart_min3 = result.period == KlinePeriod::Min3;
        if matches!(result.period, KlinePeriod::Min1 | KlinePeriod::Min3) {
            self.kline_cache.ingest_canonical_result_with_blanks(
                &result,
                crate::daemon::kline_cache::CanonicalCandleSource::Realtime,
                &mut blank_minutes,
            );
            self.candle_revision = self.candle_revision.saturating_add(1);
            if std::env::var("MOO_TRACE_CANDLES")
                .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            {
                tracing::info!(target = "candle.runtime", stage = "CANDLE_PIPELINE", step = "updatekl_routed", symbol = %moo::api::helpers::format_symbol(&result.security), period = ?result.period, accepted = true, count = result.candles.len(), last_time = ?result.candles.last().map(|c| c.time.as_str()), revision = self.candle_revision, "CANDLE_PIPELINE");
            }
            for candle in &result.candles {
                if let Some(normalized) = crate::daemon::kline_cache::normalize_candle(
                    &result.security,
                    result.period,
                    candle,
                    result.update_time.clone(),
                ) {
                    self.kline_cache
                        .upsert(result.security.clone(), result.period, normalized);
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
            if let Some(parsed) = result
                .candles
                .first()
                .and_then(|candle| moo::timeline_normalization::parse_timestamp(&candle.time).ok())
            {
                let session = moo_domain::SessionId::new(moo_domain::MarketDate::new(
                    parsed.exchange_date.year(),
                    parsed.exchange_date.month() as u8,
                    parsed.exchange_date.day() as u8,
                ));
                if let Some(mut snapshot) = self.kline_cache.canonical_transport_snapshot(
                    &key.0,
                    key.1,
                    session,
                    self.candle_universe.generation,
                    self.candle_revision,
                    None,
                ) {
                    snapshot.blank_minutes = blank_minutes
                        .iter()
                        .filter(|(blank_session, _)| *blank_session == session)
                        .map(|(_, minute)| *minute)
                        .collect();
                    let _ = self
                        .event_broadcast
                        .send(IpcEvent::CanonicalCandleSnapshot(snapshot));
                    if is_chart_min3
                        && std::env::var("MOO_TRACE_CANDLES")
                            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                    {
                        tracing::info!(target = "candle.runtime", stage = "realtime_publication", symbol = %moo::api::helpers::format_symbol(&key.0), period = ?key.1, revision = self.candle_revision, "candle.runtime.realtime_publication");
                    }
                }
            }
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
            symbol = %moo::api::helpers::format_symbol(&security),
            "BasicQuote push received"
        );
        self.snapshots.update(quote.clone());
        // R3M-002/R3M-003: update the symbol-centric Rolling 3-Minute state
        // from the MOOMOO market timestamp before any view construction, and
        // publish the value for this same quote. Quotes with unusable
        // timestamps keep the store's existing current value so a single bad
        // timestamp cannot erase valid derived state.
        let mut rolling_snapshot = self.rolling_3m.current(&security);
        if let Some(timestamp_ms) = quote
            .update_timestamp
            .and_then(crate::daemon::view::basic_quote_market_timestamp_ms)
            .filter(|timestamp_ms| crate::daemon::rolling_3m::is_us_rth_timestamp_ms(*timestamp_ms))
        {
            let rolling = self
                .rolling_3m
                .update(&security, timestamp_ms, quote.cur_price);
            rolling_snapshot = rolling.snapshot;
            if rolling.disposition != moo_domain::Rolling3mUpdateDisposition::Accepted {
                tracing::debug!(
                    symbol = %moo::api::helpers::format_symbol(&security),
                    disposition = ?rolling.disposition,
                    "R3M rolling update not accepted"
                );
            }
        }
        let rolling_3m_pct = crate::daemon::rolling_3m::valid_pct(rolling_snapshot);
        self.market_data.mirror_quote(&quote);
        tracing::debug!(
            symbol = %moo::api::helpers::format_symbol(&security),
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
                rolling_3m_pct,
                |feed| self.feed_leases.has_active_lease(&security, feed),
            );
            let receiver_count = self.event_broadcast.send(IpcEvent::SymbolViewUpdated(view));
            tracing::debug!(
                symbol = %moo::api::helpers::format_symbol(&security),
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
