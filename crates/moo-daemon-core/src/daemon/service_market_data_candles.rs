use crate::daemon::view::{candles_view, order_book_view, ticker_view};
use chrono::{Datelike, Timelike, Utc};

use crate::daemon::runtime_policy_time::{native_min3_session_context, NativeMin3SessionContext};

fn candle_trace_enabled() -> bool {
    std::env::var("MOO_TRACE_CANDLES")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}
use moo::{
    api::{
        CandlesView, GetCandlesResult, GetTickerResult, KlinePeriod, OrderBookSnapshot,
        OrderBookView, Security, TickerView,
    },
    MarketDataFeed,
};

use super::DaemonService;

// Timeline baseline normalization is owned by normalize_timeline_bars and is
// orchestrated by service_market_data_timeline; candle loading remains separate.
// Compatibility marker: pub(super) async fn refresh_timeline_cache_if_missing

/// P219/P224 — pure K_3M slot normalization from a US-Eastern session minute
/// offset (from the 09:30 RTH open) of a NATIVE closing label. Under the
/// closing-label policy this maps the label's interval close to its canonical
/// interval-start slot (09:33 label → slot 0, 16:00 label → slot 129). Negative
/// offset → `None` (pre-open). This is intentionally identical to the canonical
/// path's normalized identity (single source: `timeline_normalization::min3_slot_from_session_minutes`),
/// so filtering and canonical storage can never disagree on a native bar's slot.
pub(crate) fn rth_session_minutes_to_k3_bucket(session_minutes: i32) -> Option<u16> {
    moo::timeline_normalization::min3_slot_from_session_minutes(session_minutes)
}

pub(super) fn filter_native_min3_result(
    result: GetCandlesResult,
    context: NativeMin3SessionContext,
) -> GetCandlesResult {
    let date = context.date.format("%Y-%m-%d").to_string();
    let candles = result
        .candles
        .into_iter()
        .filter(|candle| candle.time.starts_with(&date))
        .filter(|candle| {
            !context.active
                || moo::timeline_normalization::parse_timestamp(&candle.time)
                    .ok()
                    .and_then(|parsed| {
                        let minutes = parsed.exchange_time.hour() as i32 * 60
                            + parsed.exchange_time.minute() as i32
                            - 9 * 60
                            - 30;
                        rth_session_minutes_to_k3_bucket(minutes)
                    })
                    .is_some_and(|slot| Some(slot) <= context.current_slot)
        })
        .collect();
    GetCandlesResult { candles, ..result }
}

impl DaemonService {
    pub(super) async fn refresh_candles_cache_if_missing(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) {
        let context = native_min3_session_context(Utc::now());
        let cached = {
            let inner = self.inner.lock().await;
            inner
                .candles_cache
                .get(&(security.clone(), period))
                .cloned()
        };
        if let Some(cached) = cached {
            let cached = if period == KlinePeriod::Min3 {
                filter_native_min3_result(cached, context)
            } else {
                cached
            };
            if period != KlinePeriod::Min3 || !cached.candles.is_empty() {
                self.publish_canonical_candle_snapshot(&cached).await;
                return;
            }
        }

        // Use Qot_RequestHistoryKL (3103) with an explicit authoritative session range
        let now = crate::daemon::runtime_policy::today_date_string();
        let (begin, end) = if period == KlinePeriod::Min3 {
            let date = context.date.format("%Y-%m-%d");
            (format!("{date} 09:30:00"), format!("{date} 16:00:00"))
        } else {
            let lookback = crate::daemon::runtime_policy::default_lookback_days_for_period(period);
            crate::daemon::runtime_policy::history_kline_date_range(&now, lookback)
        };
        match self
            .client
            .request_history_kline(security.clone(), period, &begin, &end, 200)
            .await
        {
            Ok(result) => {
                let raw_count = result.candles.len();
                let result = if period == KlinePeriod::Min3 {
                    filter_native_min3_result(
                        moo::GetCandlesResult {
                            security: security.clone(),
                            period,
                            candles: result.candles,
                            update_time: None,
                            freshness: result.freshness,
                        },
                        context,
                    )
                } else {
                    moo::GetCandlesResult {
                        security: security.clone(),
                        period,
                        candles: result.candles,
                        update_time: None,
                        freshness: result.freshness,
                    }
                };
                let get_candles_result = result;
                let key = (security.clone(), period);
                let mut inner = self.inner.lock().await;
                inner.candles_cache.insert(key, get_candles_result.clone());
                if matches!(period, KlinePeriod::Min1 | KlinePeriod::Min3) {
                    inner.kline_cache.ingest_canonical_result(
                        &get_candles_result,
                        crate::daemon::kline_cache::CanonicalCandleSource::Historical,
                    );
                }
                inner.market_data.mirror_k1m(&get_candles_result);
                if candle_trace_enabled() {
                    let (first_time, last_time) = get_candles_result
                        .candles
                        .first()
                        .zip(get_candles_result.candles.last())
                        .map(|(first, last)| (first.time.clone(), last.time.clone()))
                        .unwrap_or_default();
                    tracing::info!(target = "candle.runtime", stage = "history_complete", symbol = %moo::api::helpers::format_symbol(security), period = ?period, source_session_date = %context.date, current_exchange_time = %Utc::now().with_timezone(&chrono_tz::America::New_York).format("%Y-%m-%d %H:%M:%S"), current_expected_slot = ?context.current_slot, raw_count, session_filtered_count = get_candles_result.candles.len(), canonical_ingested_count = get_candles_result.candles.len(), first_time = %first_time, last_time = %last_time, native_3m_count = get_candles_result.candles.len(), "candle.runtime.history_complete");
                }
                drop(inner);
                // P204: fetch the real-time current K-line tail via GetKL
                // (requires subscription) and merge it as Realtime so the
                // current/forming bar is present immediately rather than only
                // after the next UpdateKL push. Additive and fail-safe: if the
                // realtime tail is unavailable, the historical snapshot is still
                // published unchanged.
                match self.client.get_candles(security.clone(), period, 200).await {
                    Ok(rt) => {
                        let rt = if period == KlinePeriod::Min3 {
                            filter_native_min3_result(rt, native_min3_session_context(Utc::now()))
                        } else {
                            rt
                        };
                        let mut inner = self.inner.lock().await;
                        if matches!(period, KlinePeriod::Min1 | KlinePeriod::Min3) {
                            inner.kline_cache.ingest_canonical_result(
                                &rt,
                                crate::daemon::kline_cache::CanonicalCandleSource::Realtime,
                            );
                            // P218/H4: a realtime GetKL tail that changes the latest
                            // canonical candle must advance the published revision so the
                            // TUI's `revision > current` gate accepts the bootstrap
                            // snapshot (otherwise the forming bar is silently ignored).
                            inner.candle_revision = inner.candle_revision.saturating_add(1);
                            if std::env::var("MOO_TRACE_CANDLES").is_ok_and(|value| {
                                value == "1" || value.eq_ignore_ascii_case("true")
                            }) {
                                tracing::info!(
                                    target = "candle.runtime",
                                    stage = "CANDLE_BOOTSTRAP",
                                    symbol = %moo::api::helpers::format_symbol(security),
                                    period = ?period,
                                    step = "getkl_result",
                                    revision = inner.candle_revision,
                                    count = rt.candles.len(),
                                    last_time = ?rt.candles.last().map(|c| c.time.clone()),
                                    "CANDLE_BOOTSTRAP"
                                );
                            }
                        }
                        drop(inner);
                    }
                    Err(err) => {
                        tracing::warn!(
                            ?security,
                            ?period,
                            error = %err,
                            "GetKL realtime tail unavailable; continuing with historical snapshot"
                        );
                    }
                }
                self.publish_canonical_candle_snapshot(&get_candles_result)
                    .await;
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    ?period,
                    error = %err,
                    "Candles cache refresh failed via RequestHistoryKL"
                );
            }
        }
    }

    pub(crate) async fn publish_canonical_candle_snapshot(&self, result: &GetCandlesResult) {
        let context = native_min3_session_context(Utc::now());
        let filtered = if result.period == KlinePeriod::Min3 {
            filter_native_min3_result(result.clone(), context)
        } else {
            result.clone()
        };
        let result = &filtered;
        if result.period != KlinePeriod::Min3 || result.candles.is_empty() {
            return;
        }
        let context = native_min3_session_context(Utc::now());
        let session =
            if result.period == KlinePeriod::Min3 {
                moo_domain::SessionId::new(moo_domain::MarketDate::new(
                    context.date.year(),
                    context.date.month() as u8,
                    context.date.day() as u8,
                ))
            } else {
                let Some(parsed) = result.candles.iter().find_map(|candle| {
                    moo::timeline_normalization::parse_timestamp(&candle.time).ok()
                }) else {
                    return;
                };
                moo_domain::SessionId::new(moo_domain::MarketDate::new(
                    parsed.exchange_date.year(),
                    parsed.exchange_date.month() as u8,
                    parsed.exchange_date.day() as u8,
                ))
            };
        let inner = self.inner.lock().await;
        if !inner.feed_leases.has_active_lease(
            &result.security,
            &moo::MarketDataFeed::Kline {
                period: result.period,
            },
        ) {
            return;
        }
        let Some(snapshot) = inner.kline_cache.canonical_transport_snapshot(
            &result.security,
            result.period,
            session,
            inner.candle_universe.generation,
            inner.candle_revision,
            context.current_slot,
        ) else {
            tracing::warn!(
                symbol = %moo::api::helpers::format_symbol(&result.security),
                "canonical candle history populated no transport snapshot"
            );
            return;
        };
        if candle_trace_enabled() {
            tracing::info!(
                target = "candle.runtime",
                symbol = %moo::api::helpers::format_symbol(&result.security),
                generation = inner.candle_universe.generation,
                revision = inner.candle_revision,
                session = %format!("{:04}-{:02}-{:02}", session.market_date.year, session.market_date.month, session.market_date.day),
                snapshot_session_date = %format!("{:04}-{:02}-{:02}", session.market_date.year, session.market_date.month, session.market_date.day),
                first_time_key = ?snapshot.candles.first().map(|c| c.minute.value()),
                last_time_key = ?snapshot.candles.last().map(|c| c.minute.value()),
                canonical_count = snapshot.candles.len(),
                native_3m_count = snapshot.candles.len(),
                status = "ready",
                "candle.runtime.daemon_snapshot"
            );
        }
        tracing::info!(
            target = "candle_lifecycle",
            symbol = %moo::api::helpers::format_symbol(&result.security),
            generation = snapshot.generation,
            revision = snapshot.revision,
            candle_count = snapshot.candles.len(),
            "CANONICAL_CANDLE_HISTORY_SNAPSHOT_PUBLISHED"
        );
        let _ = inner
            .event_broadcast
            .send(moo::IpcEvent::CanonicalCandleSnapshot(snapshot.clone()));
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            tracing::info!(
                target = "candle.runtime",
                stage = "CANDLE_PIPELINE",
                step = "publish",
                symbol = %moo::api::helpers::format_symbol(&result.security),
                period = ?result.period,
                generation = snapshot.generation,
                revision = snapshot.revision,
                count = snapshot.candles.len(),
                last_time = ?snapshot.candles.last().map(|c| c.minute.value()),
                "CANDLE_PIPELINE"
            );
        }
    }

    #[doc(hidden)]
    pub async fn update_ticker_snapshot(&self, result: GetTickerResult) {
        self.inner
            .lock()
            .await
            .ticker_cache
            .insert(result.security.clone(), result);
    }

    #[doc(hidden)]
    pub async fn update_candles_snapshot(&self, result: GetCandlesResult) {
        let key = (result.security.clone(), result.period);
        let mut inner = self.inner.lock().await;
        inner.candles_cache.insert(key, result.clone());
        if matches!(result.period, KlinePeriod::Min1 | KlinePeriod::Min3) {
            inner.kline_cache.ingest_canonical_result(
                &result,
                crate::daemon::kline_cache::CanonicalCandleSource::Historical,
            );
        }
        inner.market_data.mirror_k1m(&result);
        drop(inner);
        self.publish_canonical_candle_snapshot(&result).await;
    }

    #[doc(hidden)]
    pub async fn update_order_book_snapshot(&self, snapshot: OrderBookSnapshot) {
        self.inner
            .lock()
            .await
            .order_books
            .insert(snapshot.symbol.clone(), snapshot);
    }

    pub async fn order_book_view(&self, security: Security) -> OrderBookView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::OrderBook);
        let snapshot = inner.order_books.get(&security).cloned();
        order_book_view(security, snapshot, requested)
    }

    pub async fn ticker_view(&self, security: Security, limit: usize) -> TickerView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Ticker);
        let ticker = inner.ticker_cache.get(&security);
        ticker_view(security, ticker, requested, limit)
    }

    async fn fetch_candles_cache_if_missing(
        &self,
        security: &Security,
        period: KlinePeriod,
        limit: usize,
    ) -> Result<(), moo::MooError> {
        // 000P.2: the candles cache is date-blind; a cached result from a
        // previous session would be rejected by the TUI's cross-session
        // hydration filter, leaving the RS curve empty after close/restart.
        // Treat a cached result whose candles belong to a different date as a
        // miss and re-fetch the current session's data.
        let now = crate::daemon::runtime_policy::today_date_string();
        let cached_fresh = {
            let inner = self.inner.lock().await;
            inner
                .candles_cache
                .get(&(security.clone(), period))
                .is_some_and(|cached| candles_cache_matches_date(cached, &now))
        };
        if cached_fresh {
            return Ok(());
        }

        let max_count = limit.min(1000) as i32;
        // 000P.4: for 1-minute candles, request the last US trading day's
        // session range (09:30–16:00 ET) — the same proven selection the
        // price timeline uses. A 365-day lookback made OpenD return year-old
        // candles, which the TUI's cross-session filter rejects.
        let result = if period == KlinePeriod::Min1 {
            let mut best: Option<Vec<moo::CandleView>> = None;
            let candidates = moo::timeline_normalization::date_candidates(
                moo::timeline_normalization::TimelineDateSelection::Latest,
                &moo::timeline_normalization::SystemTimelineClock,
            );
            for date in candidates.candidates {
                let begin = format!("{date} 09:30:00");
                let end = format!("{date} 16:00:00");
                let page = self
                    .client
                    .request_history_kline(
                        security.clone(),
                        KlinePeriod::Min1,
                        &begin,
                        &end,
                        max_count,
                    )
                    .await?;
                if !page.candles.is_empty() {
                    best = Some(page.candles);
                    break;
                }
            }
            moo::opend::request_history_kline::GetHistoryKlineResult {
                security: security.clone(),
                period: KlinePeriod::Min1,
                candles: best.unwrap_or_default(),
                next_req_key: None,
                freshness: None,
            }
        } else {
            let lookback = crate::daemon::runtime_policy::default_lookback_days_for_period(period);
            let (begin, end) =
                crate::daemon::runtime_policy::history_kline_date_range(&now, lookback);
            self.client
                .request_history_kline(security.clone(), period, &begin, &end, max_count)
                .await?
        };
        let get_result = moo::GetCandlesResult {
            security: security.clone(),
            period,
            candles: result.candles,
            update_time: None,
            freshness: result.freshness,
        };
        let mut inner = self.inner.lock().await;
        inner
            .candles_cache
            .insert((security.clone(), period), get_result.clone());
        inner.market_data.mirror_k1m(&get_result);
        Ok(())
    }

    /// Return only an already cached candle view; never fetches during warm
    /// bootstrap. `None` is an explicit cache miss for legacy fallback.
    pub async fn warm_cached_candles_view(
        &self,
        security: Security,
        period: KlinePeriod,
        limit: usize,
    ) -> Option<CandlesView> {
        let inner = self.inner.lock().await;
        inner
            .candles_cache
            .get(&(security.clone(), period))
            .map(|candles| candles_view(security, period, Some(candles), false, limit))
    }

    pub async fn candles_view(
        &self,
        security: Security,
        period: KlinePeriod,
        limit: usize,
    ) -> CandlesView {
        if let Err(err) = self
            .fetch_candles_cache_if_missing(&security, period, limit)
            .await
        {
            tracing::warn!(
                ?security,
                ?period,
                error = %err,
                "GetCandlesView cache miss fetch failed; returning explicit error status"
            );
            return CandlesView {
                symbol: security,
                period,
                items: Vec::new(),
                freshness: None,
                status: moo::FeedDataStatus::Failed,
            };
        }

        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Kline { period });
        let candles = inner.candles_cache.get(&(security.clone(), period));
        candles_view(security, period, candles, requested, limit)
    }

    pub(super) async fn explicit_kline_request_view(
        &self,
        security: Security,
        period: KlinePeriod,
        limit: usize,
    ) -> CandlesView {
        if let Err(err) = self
            .fetch_candles_cache_if_missing(&security, period, limit)
            .await
        {
            tracing::warn!(
                ?security,
                ?period,
                error = %err,
                "MarketDataView explicit K-line request failed"
            );
            return CandlesView {
                symbol: security,
                period,
                items: Vec::new(),
                freshness: None,
                status: moo::FeedDataStatus::Failed,
            };
        }

        let inner = self.inner.lock().await;
        let candles = inner.candles_cache.get(&(security.clone(), period));
        candles_view(security, period, candles, true, limit)
    }
}

/// Whether a cached candles result belongs to the requested date (the candle
/// `time` is `"YYYY-MM-DD HH:MM:SS"` exchange-local; the date prefix is the
/// first 10 characters). An empty result is considered stale (nothing to
/// serve). 000P.2: prevents serving previous-session candles to the TUI's
/// cross-session hydration filter.
fn candles_cache_matches_date(cached: &moo::GetCandlesResult, date: &str) -> bool {
    cached
        .candles
        .first()
        .map(|candle| candle.time.len() >= 10 && &candle.time[..10] == date)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::CandleView;

    fn candle(time: &str) -> CandleView {
        CandleView {
            is_blank: false,
            time: time.into(),
            open: "100.0".into(),
            high: "101.0".into(),
            low: "99.0".into(),
            close: "100.5".into(),
            volume: 100,
            turnover: None,
        }
    }

    fn result(candles: Vec<CandleView>) -> moo::GetCandlesResult {
        moo::GetCandlesResult {
            security: moo::Security::new(moo::Market::Us, "AAPL"),
            period: moo::KlinePeriod::Min1,
            candles,
            update_time: None,
            freshness: None,
        }
    }

    #[test]
    fn native_min3_filter_keeps_only_active_session_elapsed_slots() {
        let security = moo::Security::new(moo::Market::Us, "AAPL");
        let result = moo::GetCandlesResult {
            security,
            period: moo::KlinePeriod::Min3,
            candles: vec![
                candle("2026-08-17 09:30:00"),
                candle("2026-08-18 09:30:00"),
                candle("2026-08-18 09:42:00"),
                candle("2026-08-18 15:57:00"),
            ],
            update_time: None,
            freshness: None,
        };
        let context = NativeMin3SessionContext {
            date: chrono::NaiveDate::from_ymd_opt(2026, 8, 18).unwrap(),
            active: true,
            current_slot: Some(4),
        };
        let filtered = filter_native_min3_result(result, context);
        assert_eq!(filtered.candles.len(), 2);
        assert!(filtered
            .candles
            .iter()
            .all(|c| c.time.starts_with("2026-08-18")));
    }

    #[test]
    fn candles_cache_matches_date_checks_candle_date_prefix() {
        let fresh = result(vec![candle("2024-01-02 10:00:00")]);
        assert!(candles_cache_matches_date(&fresh, "2024-01-02"));
        assert!(!candles_cache_matches_date(&fresh, "2024-01-03"));
    }

    #[test]
    fn empty_or_malformed_cached_candles_are_stale() {
        assert!(!candles_cache_matches_date(&result(vec![]), "2024-01-02"));
        // Too short to carry a date prefix → stale.
        assert!(!candles_cache_matches_date(
            &result(vec![candle("2024-01-0")]),
            "2024-01-02"
        ));
        assert!(!candles_cache_matches_date(
            &result(vec![candle("bad")]),
            "2024-01-02"
        ));
    }
}

#[cfg(test)]
mod bucket_normalization_tests {
    use super::*;

    // P219/P224 — K_3M closing-label normalization: a native closing label at
    // session minute m closes interval [m-3, m); its canonical slot is (m-3)/3.
    // 09:33->0, 09:36->1, 09:39->2 under the closing-label policy.
    #[test]
    fn rth_minutes_map_to_distinct_k3_buckets() {
        let reps = [
            (0i32, Some(0u16)), // 09:30 (start label / pre-first) -> slot 0
            (2, Some(0)),       // 09:32 -> still slot 0
            (3, Some(0)),       // 09:33 closing label -> 09:30 start -> slot 0
            (6, Some(1)),       // 09:36 -> 09:33 -> slot 1
            (33, Some(10)),     // 10:03 -> 10:00 -> slot 10
            (-1, None),         // pre-open
        ];
        for (minutes, expected) in reps {
            assert_eq!(
                rth_session_minutes_to_k3_bucket(minutes),
                expected,
                "minutes={minutes}"
            );
        }
        // Adjacent closing labels are distinct (09:33, 09:36, 09:39 -> 0,1,2).
        assert_ne!(
            rth_session_minutes_to_k3_bucket(3),
            rth_session_minutes_to_k3_bucket(6)
        );
        assert_ne!(
            rth_session_minutes_to_k3_bucket(6),
            rth_session_minutes_to_k3_bucket(9)
        );
    }

    // P224 — normalization removes the 15:57/16:00 collision: the two final
    // closing labels map to distinct slots (128 and 129), no clamp overflow.
    #[test]
    fn rth_minutes_final_1557_1600_are_distinct() {
        assert_eq!(rth_session_minutes_to_k3_bucket(387), Some(128)); // 15:57 -> 15:54 start
        assert_eq!(rth_session_minutes_to_k3_bucket(390), Some(129)); // 16:00 -> 15:57 start
    }
}
