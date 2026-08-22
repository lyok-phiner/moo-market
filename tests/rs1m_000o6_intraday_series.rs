//! RS1m Phase 000O.6 — Intraday Series and Chart Data Model.
//!
//! Defines the production chart-data model `RSIntradaySeries` and the single
//! authoritative transformation `RSIntradaySnapshot → RSIntradaySeries`.
//! No layout or visual rendering work is performed here.
//!
//! Failing-first: these tests reference `RSIntradaySeries`, `SeriesPointKind`,
//! and `RSIntradaySeries::from_snapshot`, none of which existed before this
//! phase (compile errors on the pre-change tree).

use moo_domain::{
    DaySeries, MarketDate, MinuteIndex, RS1mSample, RS1mSampleStatus, SessionId, Symbol, UtcMillis,
};
use moo_tui_core::tui_rs_data::{RSIntradaySeries, RSIntradaySnapshot, SeriesPointKind};

fn sample(symbol: &str, status: RS1mSampleStatus, value: Option<f64>) -> RS1mSample {
    RS1mSample {
        symbol: Symbol::parse_qualified(symbol).unwrap(),
        benchmark: Symbol::parse_qualified("US.QQQ").unwrap(),
        minute_ts: UtcMillis::from_unix_millis(1_704_205_800_000),
        value: value.map(|v| moo_domain::Rs1mValue::try_new(v).unwrap()),
        symbol_return: value,
        benchmark_return: Some(0.0),
        status,
        quality: Default::default(),
    }
}

fn session() -> SessionId {
    SessionId::new(MarketDate::new(2024, 1, 2))
}

fn symbol() -> Symbol {
    Symbol::parse_qualified("US.AAPL").unwrap()
}

fn benchmark() -> Symbol {
    Symbol::parse_qualified("US.QQQ").unwrap()
}

/// Build an immutable snapshot directly from (minute, sample) entries.
fn build_snapshot(entries: &[(u16, RS1mSample)], revision: u64) -> RSIntradaySnapshot {
    let mut series = DaySeries::default();
    for (minute, s) in entries {
        series.insert(MinuteIndex::try_new(*minute).unwrap(), s.clone());
    }
    RSIntradaySnapshot::from_series(session(), symbol(), benchmark(), revision, &series)
}

// ──────────────────────────────────────────────
// Determinism
// ──────────────────────────────────────────────

#[test]
fn snapshot_to_series_is_deterministic() {
    let snap = build_snapshot(
        &[(0, sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.001)))],
        3,
    );
    let a = RSIntradaySeries::from_snapshot(&snap);
    let b = RSIntradaySeries::from_snapshot(&snap);
    assert_eq!(a, b, "adapter must be deterministic");
    assert_eq!(a.revision, 3);
    assert_eq!(a.points.len(), 390);
}

// ──────────────────────────────────────────────
// Point semantics
// ──────────────────────────────────────────────

#[test]
fn valid_samples_become_points() {
    let snap = build_snapshot(
        &[
            // v2 storage: cumulative INDEX (1.0 = parity) → projected points
            // +0.001 / −0.002 after the 1.0 anchor subtraction.
            (0, sample("US.AAPL", RS1mSampleStatus::Valid, Some(1.001))),
            (1, sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.998))),
        ],
        1,
    );
    let series = RSIntradaySeries::from_snapshot(&snap);

    assert_eq!(series.points[0].kind, SeriesPointKind::Valid);
    // The 1.0 anchor subtraction introduces ~1e-16 float error; compare with
    // a tight tolerance.
    let p0 = series.points[0].value.unwrap();
    assert!((p0 - 0.001).abs() < 1e-12, "p0={p0}");
    assert!(series.points[0].is_point());
    assert_eq!(series.points[1].kind, SeriesPointKind::Valid);
    let p1 = series.points[1].value.unwrap();
    assert!((p1 - (-0.002)).abs() < 1e-12, "p1={p1}");
    assert_eq!(series.completed_minute, Some(1));
}

#[test]
fn pending_samples_not_rendered() {
    let snap = build_snapshot(
        &[
            (
                0,
                sample("US.AAPL", RS1mSampleStatus::PendingTrackedBar, None),
            ),
            (
                1,
                sample("US.AAPL", RS1mSampleStatus::PendingBenchmarkBar, None),
            ),
        ],
        1,
    );
    let series = RSIntradaySeries::from_snapshot(&snap);

    assert_eq!(series.points[0].kind, SeriesPointKind::Pending);
    assert_eq!(series.points[0].value, None);
    assert_eq!(series.points[1].kind, SeriesPointKind::Pending);
    // Pending minutes never become points.
    assert!(!series.points[0].is_point());
    assert!(!series.points[1].is_point());
}

#[test]
fn missing_samples_create_gaps() {
    let snap = build_snapshot(
        &[
            (0, sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.001))),
            (
                2,
                sample("US.AAPL", RS1mSampleStatus::MissingBenchmarkBar, None),
            ),
        ],
        1,
    );
    let series = RSIntradaySeries::from_snapshot(&snap);

    // Minute 1 has no stored sample but lies within the completed range → gap.
    assert_eq!(series.points[1].kind, SeriesPointKind::Missing);
    // Minute 2 has an explicit Missing status → gap.
    assert_eq!(series.points[2].kind, SeriesPointKind::Missing);
    assert!(!series.points[1].is_point());
    assert!(!series.points[2].is_point());
}

#[test]
fn invalid_samples_break_curve() {
    let snap = build_snapshot(
        &[
            (0, sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.001))),
            (
                1,
                sample("US.AAPL", RS1mSampleStatus::MismatchedMinute, None),
            ),
            (
                2,
                sample("US.AAPL", RS1mSampleStatus::InvalidTrackedBar, None),
            ),
        ],
        1,
    );
    let series = RSIntradaySeries::from_snapshot(&snap);

    assert_eq!(series.points[1].kind, SeriesPointKind::Invalid);
    assert_eq!(series.points[2].kind, SeriesPointKind::Invalid);
    assert!(!series.points[1].is_point());
    assert!(!series.points[2].is_point());
}

#[test]
fn completed_minute_only() {
    let snap = build_snapshot(
        &[(0, sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.001)))],
        1,
    );
    let series = RSIntradaySeries::from_snapshot(&snap);

    assert_eq!(series.completed_minute, Some(0));
    // Minutes beyond the completed minute are Future (blank), never points.
    assert_eq!(series.points[5].kind, SeriesPointKind::Future);
    assert_eq!(series.points[389].kind, SeriesPointKind::Future);
    assert!(!series.points[389].is_point());
}

// ──────────────────────────────────────────────
// Axis contracts
// ──────────────────────────────────────────────

#[test]
fn zero_axis_always_present() {
    // Even with no valid data the zero axis contract holds.
    let empty = RSIntradaySeries::from_snapshot(&build_snapshot(&[], 0));
    assert_eq!(empty.zero_axis.zero_value, 0.0);
    assert!(empty.vertical_range.contains_zero());
    assert_eq!(empty.points[0].kind, SeriesPointKind::Future);

    let series = RSIntradaySeries::from_snapshot(&build_snapshot(
        &[(0, sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.001)))],
        1,
    ));
    assert_eq!(series.zero_axis.zero_value, 0.0);
    assert!(series.vertical_range.contains_zero());
}

#[test]
fn symmetric_vertical_range() {
    let snap = build_snapshot(
        &[
            // v2 storage: index form → projected extremes +0.002 / −0.004.
            (0, sample("US.AAPL", RS1mSampleStatus::Valid, Some(1.002))),
            (1, sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.996))),
        ],
        1,
    );
    let series = RSIntradaySeries::from_snapshot(&snap);

    let range = series.vertical_range;
    // max_abs from the valid extremes: |−0.004| = 0.004; padded ×1.10.
    let expected_padded = (0.004_f64 * 1.10).max(0.001);
    assert!((range.max_abs - expected_padded).abs() < 1e-12);
    assert!(
        (range.min + range.max).abs() < 1e-12,
        "symmetric around zero"
    );
    assert!((range.min + expected_padded).abs() < 1e-12);
    assert!((range.max - expected_padded).abs() < 1e-12);
    assert!(range.contains_zero());
}
