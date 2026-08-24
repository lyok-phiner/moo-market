//! R3M-002 — daemon-owned, symbol-centric Rolling 3-Minute state.
//!
//! One `Rolling3mBuffer` per canonical `Security`, updated passively from
//! canonical Basic Quote pushes. Deliberately not keyed by slot, row,
//! subscriber, or feed-lease owner: one security has one rolling history
//! regardless of how many consumers need it.
//!
//! No subscription behavior, IPC publication, or lifecycle policy lives here;
//! reset primitives exist for a later reconnect/session phase.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveTime, Utc};
use chrono_tz::America::New_York;
use moo::api::Security;
use moo_domain::{Rolling3mBuffer, Rolling3mSnapshot, Rolling3mUpdateDisposition};

/// R3M-003 publication mapping shared by every `SymbolView` constructor:
/// only a `Valid` snapshot publishes a percentage; warming-up/absent state
/// publishes `None`.
pub(crate) fn is_us_rth_timestamp_ms(timestamp_ms: i64) -> bool {
    let Some(utc) = DateTime::<Utc>::from_timestamp_millis(timestamp_ms) else {
        return false;
    };
    let eastern = utc.with_timezone(&New_York);
    let weekday = eastern.weekday().number_from_monday();
    if weekday > 5 {
        return false;
    }
    let time = eastern.time();
    let open = NaiveTime::from_hms_opt(9, 30, 0).unwrap();
    let close = NaiveTime::from_hms_opt(16, 0, 0).unwrap();
    time >= open && time <= close
}

pub(crate) fn valid_pct(snapshot: Option<Rolling3mSnapshot>) -> Option<f64> {
    match snapshot {
        Some(Rolling3mSnapshot::Valid { pct, .. }) => Some(pct),
        _ => None,
    }
}

/// Result of one rolling-store update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rolling3mStoreUpdate {
    pub(crate) disposition: Rolling3mUpdateDisposition,
    /// `None` when the security has no rolling state yet (e.g. rejected before
    /// any valid sample existed).
    pub(crate) snapshot: Option<Rolling3mSnapshot>,
}

/// R3M-006 reconnect policy: any CONFIRMED new connection generation
/// invalidates all rolling history exactly once. Pure and deterministic so the
/// exactly-once guarantee is unit-testable without a live OpenD.
pub(crate) fn apply_generation_policy(
    store: &mut Rolling3mStore,
    last_generation: &mut Option<u64>,
    generation: u64,
) -> bool {
    if *last_generation == Some(generation) {
        return false;
    }
    *last_generation = Some(generation);
    store.reset_all();
    true
}

/// Symbol-keyed rolling 3-minute buffers.
#[derive(Debug, Default)]
pub(crate) struct Rolling3mStore {
    buffers: HashMap<Security, Rolling3mBuffer>,
}

impl Rolling3mStore {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Update one security's buffer from a Basic Quote market timestamp (ms)
    /// and current price.
    ///
    /// Obviously invalid prices are rejected before map insertion so an
    /// invalid first sample cannot create an empty entry; the R3M-001 core
    /// remains the authoritative validator for everything else.
    pub(crate) fn update(
        &mut self,
        security: &Security,
        timestamp_ms: i64,
        price: f64,
    ) -> Rolling3mStoreUpdate {
        if !price.is_finite() || price <= 0.0 {
            // R3M-006: invalid prices are rejected BEFORE the continuity guard
            // so a far-future timestamp on a garbage price packet can never
            // destroy valid rolling history.
            return Rolling3mStoreUpdate {
                disposition: Rolling3mUpdateDisposition::RejectedInvalidPrice,
                snapshot: self.current(security),
            };
        }
        // R3M-006 continuity guard: a valid-price sample whose market
        // timestamp is strictly more than one rolling window past the latest
        // accepted sample proves a data gap; prior history cannot provide a
        // trustworthy anchor and must be discarded before the sample is
        // accepted as the first warm-up entry.
        //
        // Out-of-order (<latest) and duplicate (==latest) timestamps never
        // trigger the guard. Exact 180_000 ms delta stays valid because only
        // deltas STRICTLY greater than the window reset.
        if let Some(buffer) = self.buffers.get(security) {
            let latest = buffer.current().current_timestamp_ms();
            let gap_exceeds_window = timestamp_ms
                .checked_sub(latest)
                .is_some_and(|delta| delta > moo_domain::ROLLING_WINDOW_MILLIS);
            if timestamp_ms > latest && gap_exceeds_window {
                tracing::debug!(
                    symbol = %moo::api::helpers::format_symbol(security),
                    latest,
                    incoming = timestamp_ms,
                    "R3M rolling continuity gap exceeded window; resetting symbol"
                );
                self.buffers.remove(security);
            }
        }
        let buffer = self.buffers.entry(security.clone()).or_default();
        let (disposition, snapshot) = buffer.update(timestamp_ms, price);
        Rolling3mStoreUpdate {
            disposition,
            snapshot: Some(snapshot),
        }
    }

    /// Current rolling snapshot for one security, if any state exists.
    pub(crate) fn current(&self, security: &Security) -> Option<Rolling3mSnapshot> {
        self.buffers.get(security).map(Rolling3mBuffer::current)
    }

    /// Remove one security's rolling state entirely.
    ///
    /// P242-style lifecycle note: reset primitives are required by R3M-002 but
    /// intentionally not wired into reconnect/session policy yet (a later
    /// R3M phase decides that); hence `allow(dead_code)` is scoped here.
    #[allow(dead_code)]
    pub(crate) fn reset_symbol(&mut self, security: &Security) {
        self.buffers.remove(security);
    }

    /// Remove all rolling state.
    #[allow(dead_code)]
    pub(crate) fn reset_all(&mut self) {
        self.buffers.clear();
    }

    /// Number of tracked securities. Test-only introspection.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.buffers.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::fanout::FanoutState;
    use crate::daemon::service::Inner;
    use moo::{IpcEvent, MarketDataFeed};
    use moo_domain::ROLLING_WINDOW_MILLIS;
    use moo_subscription_runtime::{FeedLeaseOwner, SubscriberId};

    fn security(code: &str) -> Security {
        Security::new(moo::Market::Us, code)
    }

    fn quote(security: &Security, ts_ms: i64, price: f64) -> moo::api::BasicQuote {
        moo::api::BasicQuote {
            security: security.clone(),
            name: None,
            is_suspended: false,
            cur_price: price,
            last_close_price: 100.0,
            open_price: price,
            high_price: price,
            low_price: price,
            volume: 0,
            turnover: 0.0,
            turnover_rate: 0.0,
            amplitude: 0.0,
            update_time: None,
            update_timestamp: Some((1_767_364_200_000i64 + ts_ms) as f64 / 1000.0),
        }
    }

    fn route(inner: &mut Inner, q: moo::api::BasicQuote) -> Option<f64> {
        let mut rx = inner.event_broadcast.subscribe();
        FanoutState::route_basic_quote(inner, q);
        match rx.try_recv().expect("SymbolViewUpdated emitted") {
            IpcEvent::SymbolViewUpdated(view) => view.rolling_3m_pct,
            other => panic!("expected SymbolViewUpdated, got {other:?}"),
        }
    }

    fn activate_lease(inner: &mut Inner, security: &Security) {
        inner.feed_leases.ensure(
            FeedLeaseOwner::session(SubscriberId(1)),
            security.clone(),
            MarketDataFeed::BasicQuote,
        );
    }

    // ── R3M-002 store behavior ──

    #[test]
    fn per_security_isolation_independent_results() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        let qqq = security("QQQ");

        store.update(&spy, 0, 100.0);
        store.update(&qqq, 0, 200.0);
        store.update(&spy, 180_000, 101.0);
        store.update(&qqq, 180_000, 198.0);

        match store.current(&spy).expect("SPY state") {
            Rolling3mSnapshot::Valid { pct, .. } => assert!((pct - 1.0).abs() < 1e-9),
            other => panic!("expected Valid for SPY, got {other:?}"),
        }
        match store.current(&qqq).expect("QQQ state") {
            Rolling3mSnapshot::Valid { pct, .. } => assert!((pct + 1.0).abs() < 1e-9),
            other => panic!("expected Valid for QQQ, got {other:?}"),
        }
    }

    #[test]
    fn repeated_updates_reuse_one_buffer_entry() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 90_000, 100.5);
        store.update(&spy, 180_000, 101.0);
        assert_eq!(store.len(), 1);
        assert!(matches!(
            store.current(&spy),
            Some(Rolling3mSnapshot::Valid { .. })
        ));
    }

    #[test]
    fn invalid_price_preserves_existing_state_and_avoids_entry_creation() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 180_000, 101.0);
        let before = store.current(&spy);

        let update = store.update(&spy, 190_000, f64::NAN);
        assert_eq!(
            update.disposition,
            Rolling3mUpdateDisposition::RejectedInvalidPrice
        );
        assert_eq!(update.snapshot, before);

        let mut fresh = Rolling3mStore::new();
        let update = fresh.update(&security("NVDA"), 0, -5.0);
        assert_eq!(
            update.disposition,
            Rolling3mUpdateDisposition::RejectedInvalidPrice
        );
        assert_eq!(update.snapshot, None);
        assert_eq!(fresh.len(), 0);
    }

    #[test]
    fn duplicate_market_timestamp_replaces_latest_price() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 180_000, 101.0);
        let update = store.update(&spy, 180_000, 102.0);
        assert_eq!(
            update.disposition,
            Rolling3mUpdateDisposition::ReplacedLatestTimestamp
        );
        assert!(matches!(
            update.snapshot,
            Some(Rolling3mSnapshot::Valid { pct, .. }) if (pct - 2.0).abs() < 1e-9
        ));
    }

    #[test]
    fn reset_symbol_removes_only_that_security() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        let qqq = security("QQQ");
        store.update(&spy, 0, 100.0);
        store.update(&qqq, 0, 200.0);

        store.reset_symbol(&spy);
        assert_eq!(store.current(&spy), None);
        assert!(matches!(
            store.current(&qqq),
            Some(Rolling3mSnapshot::WarmingUp { .. })
        ));
    }

    #[test]
    fn reset_all_clears_every_security() {
        let mut store = Rolling3mStore::new();
        store.update(&security("SPY"), 0, 100.0);
        store.update(&security("QQQ"), 0, 200.0);
        store.reset_all();
        assert_eq!(store.len(), 0);
        assert_eq!(store.current(&security("SPY")), None);
    }

    #[test]
    fn market_timestamp_conversion_matches_freshness_convention() {
        use crate::daemon::view::basic_quote_market_timestamp_ms;
        assert_eq!(
            basic_quote_market_timestamp_ms(1_700_000_000.125),
            Some(1_700_000_000_125)
        );
        assert_eq!(
            basic_quote_market_timestamp_ms(1_700_000_000.125_4),
            Some(1_700_000_000_125)
        );
        assert_eq!(
            basic_quote_market_timestamp_ms(1_700_000_000.125_6),
            Some(1_700_000_000_126)
        );
        assert_eq!(basic_quote_market_timestamp_ms(f64::NAN), None);
        assert_eq!(basic_quote_market_timestamp_ms(f64::INFINITY), None);
        assert_eq!(basic_quote_market_timestamp_ms(-1.0), None);
        assert_eq!(basic_quote_market_timestamp_ms(1.0e300), Some(i64::MAX));
    }

    #[test]
    fn rth_admission_is_dst_aware_and_session_bounded() {
        let open = chrono::DateTime::parse_from_rfc3339("2026-01-02T14:30:00Z")
            .unwrap()
            .timestamp_millis();
        assert!(is_us_rth_timestamp_ms(open));
        assert!(is_us_rth_timestamp_ms(open + 180_000));
        assert!(!is_us_rth_timestamp_ms(open - 1));
        assert!(is_us_rth_timestamp_ms(
            chrono::DateTime::parse_from_rfc3339("2026-01-02T21:00:00Z")
                .unwrap()
                .timestamp_millis()
        ));
        assert!(!is_us_rth_timestamp_ms(
            chrono::DateTime::parse_from_rfc3339("2026-01-02T21:00:01Z")
                .unwrap()
                .timestamp_millis()
        ));
        assert!(!is_us_rth_timestamp_ms(
            chrono::DateTime::parse_from_rfc3339("2026-01-03T15:00:00Z")
                .unwrap()
                .timestamp_millis()
        ));
    }

    #[test]
    fn premarket_and_after_hours_quotes_do_not_seed_or_mutate_rth_state() {
        let mut inner = Inner::default();
        let spy = security("SPY");
        let premarket = quote(&spy, -3_600_000, 99.0);
        FanoutState::route_basic_quote(&mut inner, premarket);
        assert_eq!(inner.rolling_3m.current(&spy), None);

        FanoutState::route_basic_quote(&mut inner, quote(&spy, 0, 100.0));
        FanoutState::route_basic_quote(&mut inner, quote(&spy, 180_000, 101.0));
        let before_after_hours = inner.rolling_3m.current(&spy);
        assert!(matches!(
            before_after_hours,
            Some(Rolling3mSnapshot::Valid { pct, .. }) if (pct - 1.0).abs() < 1e-9
        ));
        FanoutState::route_basic_quote(&mut inner, quote(&spy, 23_400_001, 150.0));
        assert_eq!(inner.rolling_3m.current(&spy), before_after_hours);
    }

    #[test]
    fn publication_mapping_covers_all_snapshot_states() {
        use super::valid_pct;
        assert_eq!(valid_pct(None), None);
        assert_eq!(
            valid_pct(Some(Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 1
            })),
            None
        );
        assert_eq!(
            valid_pct(Some(Rolling3mSnapshot::Valid {
                current_timestamp_ms: 180_000,
                anchor_timestamp_ms: 0,
                pct: 1.5
            })),
            Some(1.5)
        );
    }

    // ── R3M-002 routing-order evidence ──

    #[test]
    fn route_basic_quote_updates_rolling_state_before_fanout() {
        let mut inner = Inner::default();
        let spy = security("SPY");

        FanoutState::route_basic_quote(&mut inner, quote(&spy, 0, 100.0));
        FanoutState::route_basic_quote(&mut inner, quote(&spy, 180_000, 101.0));

        match inner.rolling_3m.current(&spy).expect("rolling state") {
            Rolling3mSnapshot::Valid {
                current_timestamp_ms,
                anchor_timestamp_ms,
                pct,
            } => {
                assert_eq!(current_timestamp_ms, 1_767_364_380_000);
                assert_eq!(anchor_timestamp_ms, 1_767_364_200_000);
                assert!((pct - 1.0).abs() < 1e-9);
            }
            other => panic!("expected Valid after routed quotes, got {other:?}"),
        }

        let mut missing_ts = quote(&spy, 360_000, 105.0);
        missing_ts.update_timestamp = None;
        FanoutState::route_basic_quote(&mut inner, missing_ts);
        assert!(matches!(
            inner.rolling_3m.current(&spy),
            Some(Rolling3mSnapshot::Valid {
                current_timestamp_ms: 1_767_364_380_000,
                ..
            })
        ));
    }

    // ── R3M-006 lifecycle continuity ──

    #[test]
    fn r3m006_exact_window_gap_remains_valid() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 180_000, 101.0);
        assert!(matches!(
            store.current(&spy),
            Some(Rolling3mSnapshot::Valid { pct, .. }) if (pct - 1.0).abs() < 1e-9
        ));
    }

    #[test]
    fn r3m006_gap_of_180_001_resets_and_rewarms() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 180_000, 101.0);

        // Latest accepted sample is 180_000; delta 180_001 > window ⇒ reset.
        let update = store.update(&spy, 360_001, 110.0);
        assert!(matches!(
            update.snapshot,
            Some(Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 360_001
            })
        ));

        // Fresh window: next sample at exactly +180_000 becomes valid again.
        let update = store.update(&spy, 540_001, 111.0);
        assert!(matches!(
            update.snapshot,
            Some(Rolling3mSnapshot::Valid {
                anchor_timestamp_ms: 360_001,
                ..
            })
        ));
    }

    #[test]
    fn r3m006_long_gap_resets_only_affected_symbol() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        let qqq = security("QQQ");
        store.update(&spy, 0, 100.0);
        store.update(&qqq, 0, 200.0);
        store.update(&qqq, 180_000, 198.0); // QQQ reaches Valid before the gap
        store.update(&spy, 172_800_000, 105.0); // overnight-sized gap

        assert!(matches!(
            store.current(&spy),
            Some(Rolling3mSnapshot::WarmingUp { .. })
        ));
        assert!(matches!(
            store.current(&qqq),
            Some(Rolling3mSnapshot::Valid { .. })
        ));
    }

    #[test]
    fn r3m006_out_of_order_packet_does_not_reset() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 200_000, 110.0);
        let before = store.current(&spy);

        let update = store.update(&spy, 150_000, 999.0);
        assert_eq!(
            update.disposition,
            Rolling3mUpdateDisposition::IgnoredOutOfOrder
        );
        assert_eq!(update.snapshot, before);
    }

    #[test]
    fn r3m006_duplicate_timestamp_does_not_reset() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 180_000, 101.0);
        let before = store.current(&spy);

        let update = store.update(&spy, 180_000, 102.0);
        assert_eq!(
            update.disposition,
            Rolling3mUpdateDisposition::ReplacedLatestTimestamp
        );
        assert_ne!(update.snapshot, before);
        assert!(matches!(
            update.snapshot,
            Some(Rolling3mSnapshot::Valid { .. })
        ));
    }

    #[test]
    fn r3m006_invalid_price_with_far_future_timestamp_does_not_reset_history() {
        let mut store = Rolling3mStore::new();
        let spy = security("SPY");
        store.update(&spy, 0, 100.0);
        store.update(&spy, 180_000, 101.0);
        let valid_before = store.current(&spy);

        let update = store.update(&spy, 10 * ROLLING_WINDOW_MILLIS, f64::NAN);
        assert_eq!(
            update.disposition,
            Rolling3mUpdateDisposition::RejectedInvalidPrice
        );
        assert_eq!(update.snapshot, valid_before);

        let update = store.update(&spy, 190_000, 101.5);
        assert!(matches!(
            update.snapshot,
            Some(Rolling3mSnapshot::Valid { .. })
        ));
    }

    #[test]
    fn r3m006_generation_policy_resets_exactly_once_and_clears_all() {
        use super::apply_generation_policy;
        let mut store = Rolling3mStore::new();
        let mut last_generation: Option<u64> = None;
        store.update(&security("SPY"), 0, 100.0);
        store.update(&security("QQQ"), 0, 200.0);

        assert!(apply_generation_policy(&mut store, &mut last_generation, 7));
        assert_eq!(store.len(), 0);
        assert_eq!(last_generation, Some(7));

        store.update(&security("SPY"), 0, 100.0);
        assert!(!apply_generation_policy(
            &mut store,
            &mut last_generation,
            7
        ));
        assert_eq!(store.len(), 1, "fresh warm-up survives duplicate callbacks");

        assert!(apply_generation_policy(&mut store, &mut last_generation, 8));
        assert_eq!(store.len(), 0);
    }

    // ── R3M-006 route/publication behavior ──

    #[test]
    fn r3m006_gap_reset_publishes_none_on_same_event() {
        let mut inner = Inner::default();
        let spy = security("SPY");
        activate_lease(&mut inner, &spy);

        assert!(route(&mut inner, quote(&spy, 0, 100.0)).is_none());
        assert!(route(&mut inner, quote(&spy, 180_000, 101.0)).is_some());

        let published = route(&mut inner, quote(&spy, 360_001, 110.0));
        assert_eq!(
            published, None,
            "gap-reset quote must publish None on the same event"
        );
    }

    #[test]
    fn r3m006_fresh_post_reset_window_publishes_valid_on_boundary_update() {
        let mut inner = Inner::default();
        let spy = security("SPY");
        activate_lease(&mut inner, &spy);
        let _ = route(&mut inner, quote(&spy, 0, 100.0));
        let _ = route(&mut inner, quote(&spy, 360_001, 110.0)); // gap reset

        let published = route(&mut inner, quote(&spy, 540_001, 111.0));
        match published {
            Some(pct) => assert!((pct - (111.0 / 110.0 - 1.0) * 100.0).abs() < 1e-9),
            other => panic!("fresh boundary must publish Some, got {other:?}"),
        }
    }

    #[test]
    fn r3m006_invalid_and_out_of_order_keep_publishing_existing_value() {
        let mut inner = Inner::default();
        let spy = security("SPY");
        activate_lease(&mut inner, &spy);
        let _ = route(&mut inner, quote(&spy, 0, 100.0));
        let valid = route(&mut inner, quote(&spy, 180_000, 101.0));
        assert!(valid.is_some());

        let invalid_price = route(&mut inner, quote(&spy, 360_000, -5.0));
        assert_eq!(invalid_price, valid, "invalid price keeps prior value");

        let out_of_order = route(&mut inner, quote(&spy, 150_000, 123.0));
        assert_eq!(out_of_order, valid, "out-of-order keeps prior value");
    }

    #[test]
    fn r3m006_generation_invalidation_clears_store_without_subscription_churn() {
        let mut inner = Inner::default();
        let spy = security("SPY");
        activate_lease(&mut inner, &spy);
        let leases_before = inner
            .feed_leases
            .has_active_lease(&spy, &MarketDataFeed::BasicQuote);
        let _ = route(&mut inner, quote(&spy, 0, 100.0));
        assert!(inner.rolling_3m.current(&spy).is_some());

        assert!(crate::daemon::rolling_3m::apply_generation_policy(
            &mut inner.rolling_3m,
            &mut inner.rolling_3m_last_generation,
            42
        ));
        assert_eq!(inner.rolling_3m.current(&spy), None);

        // Subscription state untouched by rolling invalidation.
        assert_eq!(
            inner
                .feed_leases
                .has_active_lease(&spy, &MarketDataFeed::BasicQuote),
            leases_before,
            "lease must survive rolling invalidation"
        );

        // First post-reset quote warms naturally.
        let view = route(&mut inner, quote(&spy, 400_000, 102.0));
        assert_eq!(view, None, "warming up after reset");
    }
}
