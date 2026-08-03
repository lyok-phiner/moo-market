use super::service_resident_minutebar::mirror_completed_k1m;
use crate::{api::CandleView, GetCandlesResult, KlinePeriod, Market, Security};

fn candle(time: &str, close: &str) -> CandleView {
    CandleView {
        time: time.into(),
        open: "100".into(),
        high: "101".into(),
        low: "99".into(),
        close: close.into(),
        volume: 10,
        turnover: None,
    }
}

fn result(candles: Vec<CandleView>) -> GetCandlesResult {
    GetCandlesResult {
        security: Security::new(Market::Us, "AAPL"),
        period: KlinePeriod::Min1,
        candles,
        update_time: None,
        freshness: None,
    }
}

#[test]
fn historical_batch_publishes_completed_minutebars_and_retains_latest_pending() {
    let mut inner = super::service_core::Inner::default();
    mirror_completed_k1m(
        &mut inner,
        &result(vec![
            candle("2026-08-03 09:30:00", "100.5"),
            candle("2026-08-03 09:31:00", "101.5"),
        ]),
    );
    let manifest = inner.market_data.resident_session_cache.manifest();
    assert_eq!(manifest.current.len(), 1);
    assert_eq!(
        manifest.current[0].product_id.kind,
        moo_domain::ProductKind::CanonicalMinuteBar
    );
    assert_eq!(inner.market_data.minute_bar_pending.len(), 1);
}

#[test]
fn live_next_minute_completes_pending_and_correction_replaces_once() {
    let mut inner = super::service_core::Inner::default();
    mirror_completed_k1m(
        &mut inner,
        &result(vec![candle("2026-08-03 09:30:00", "100.5")]),
    );
    mirror_completed_k1m(
        &mut inner,
        &result(vec![candle("2026-08-03 09:31:00", "101.5")]),
    );
    let first = inner.market_data.resident_session_cache.manifest().current[0].clone();
    assert_eq!(
        first.product_id.represented_date.as_deref(),
        Some("2026-08-03")
    );
    // Corrected candle for the already-completed 09:30 minute arrives while
    // 09:31 is still pending; it must replace once with a newer revision and
    // must not displace the pending 09:31 minute.
    mirror_completed_k1m(
        &mut inner,
        &result(vec![candle("2026-08-03 09:30:00", "100.7")]),
    );
    let corrected = inner.market_data.resident_session_cache.manifest().current[0].clone();
    assert_ne!(first.revision, corrected.revision);
    assert_eq!(inner.market_data.resident_replay.fence(), 2);
}

#[test]
fn resident_rollover_promotes_previous_date_before_new_current() {
    let mut inner = super::service_core::Inner::default();
    mirror_completed_k1m(
        &mut inner,
        &result(vec![
            candle("2026-08-03 09:30:00", "100.5"),
            candle("2026-08-03 09:31:00", "101.5"),
        ]),
    );
    mirror_completed_k1m(
        &mut inner,
        &result(vec![
            candle("2026-08-04 09:30:00", "100.5"),
            candle("2026-08-04 09:31:00", "101.5"),
        ]),
    );
    let manifest = inner.market_data.resident_session_cache.manifest();
    assert_eq!(manifest.current_date.as_deref(), Some("2026-08-04"));
    assert_eq!(
        manifest.latest_completed_date.as_deref(),
        Some("2026-08-03")
    );
}
