use super::*;
use crate::{
    CanonicalFormingBar, Market, Security, TimelineDatasetKey, TimelineInterval,
    TimelineSessionScope, UtcMillis,
};

fn key(code: &str, date: &str) -> TimelineDatasetKey {
    TimelineDatasetKey {
        symbol: Security::new(Market::Us, code),
        requested_trading_date: date.into(),
        interval: TimelineInterval::OneMinute,
        session_scope: TimelineSessionScope::Regular,
    }
}

#[test]
fn identity_is_stable_and_revision_is_completed_only() {
    let k = key("GTLB", "2026-08-14");
    let meta = CanonicalMinuteSeriesMeta::for_timeline(
        &k,
        CanonicalSessionState::Historical,
        3,
        Some("2026-08-14 15:59:00".into()),
        "timeline:HistoricalKline",
        7,
    );
    assert_eq!(
        meta.canonical_identity(),
        &CanonicalSeriesKey::from_timeline_key(&k)
    );
    assert_eq!(meta.revision.completed_revision, 3);
    assert_eq!(meta.revision.live_revision, 0);
    assert_eq!(meta.provenance.trust, CanonicalProvenanceTrust::Canonical);
}

#[test]
fn p073_forming_bar_first_event_and_mutation_preserve_open() {
    let symbol = Security::new(Market::Us, "GTLB");
    let t0 = UtcMillis::from_unix_millis(1_700_000_000_000);
    let mut bar = CanonicalFormingBar::first(
        symbol.clone(),
        "2026-08-17",
        "2026-08-17 10:00:00",
        100.0,
        12,
        t0,
    );
    assert_eq!(bar.interval, TimelineInterval::OneMinute);
    assert_eq!(
        (bar.open, bar.high, bar.low, bar.close, bar.volume),
        (100.0, 100.0, 100.0, 100.0, 12)
    );
    bar.update(103.0, 17, UtcMillis::from_unix_millis(1_700_000_001_000));
    bar.update(98.0, 21, UtcMillis::from_unix_millis(1_700_000_002_000));
    assert_eq!(bar.open, 100.0);
    assert_eq!(
        (bar.high, bar.low, bar.close, bar.volume),
        (103.0, 98.0, 98.0, 21)
    );
}

#[test]
fn p073_repeated_authoritative_snapshot_volume_is_not_added() {
    let symbol = Security::new(Market::Us, "SPY");
    let t = UtcMillis::from_unix_millis(1_700_000_000_000);
    let mut bar =
        CanonicalFormingBar::first(symbol, "2026-08-17", "2026-08-17 10:00:00", 500.0, 1000, t);
    bar.update(501.0, 1005, t);
    bar.update(501.0, 1005, t);
    assert_eq!(
        bar.volume, 1005,
        "volume is authoritative snapshot volume, not additive"
    );
}

#[test]
fn legacy_rs_provenance_is_not_canonical() {
    let provenance = RsCanonicalProvenance::legacy_private("cumulative-session-v2");
    assert_eq!(provenance.trust, CanonicalProvenanceTrust::LegacyPrivate);
    assert!(provenance.tracked_series_key.is_none());
    assert!(provenance.benchmark_series_key.is_none());
}
