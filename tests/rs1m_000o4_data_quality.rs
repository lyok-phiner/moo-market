//! RS1m Phase 000O.4 — Data Quality and Sample Semantics.
//!
//! Establishes the explicit sample semantics contract:
//! - Renderability classification: only `Valid` samples are renderable;
//!   `Pending` / `Missing` / `Invalid` samples never become curve points.
//! - Bar validation is strict (invalid OHLC, mismatched minute, non-finite
//!   prices are rejected).
//! - Every stored sample carries quality metadata (source kind, recompute
//!   flag, replace flag) that is stable under duplicate processing.
//!
//! These tests were authored before the implementation (failing-first):
//! `render_class` / `is_renderable`, the `Pending*` statuses, and the quality
//! metadata field did not exist and the target failed to compile.

use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{
    calculate_rs1m, MarketDate, MinuteIndex, OneMinuteBar, RS1mSample, RS1mSampleQuality,
    RS1mSampleStatus, SampleRenderClass, SampleSourceKind, SessionId, Symbol, UtcMillis,
};

const MIN0: u64 = 1_704_205_800_000; // 2024-01-02 09:30 ET
const MIN1: u64 = 1_704_205_860_000; // 2024-01-02 09:31 ET

fn mk_ev(security: &str, price: &str, ts: u64) -> NormalizedMarketEvent {
    NormalizedMarketEvent {
        security: security.to_string(),
        sub_type: "BasicQuote".to_string(),
        timestamp_ms: ts,
        payload: NormalizedPayload::QuoteData {
            last_price: Some(price.to_string()),
            volume: Some(100),
            change_rate: None,
        },
    }
}

fn new_runtime() -> RSPipelineRuntime {
    let mut runtime = RSPipelineRuntime::new();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime.start_session(SessionId::new(MarketDate::new(2024, 1, 2)));
    runtime
}

fn sample(status: RS1mSampleStatus) -> RS1mSample {
    RS1mSample {
        symbol: Symbol::parse_qualified("US.AAPL").unwrap(),
        benchmark: Symbol::parse_qualified("US.QQQ").unwrap(),
        minute_ts: UtcMillis::from_unix_millis(MIN0 as i64),
        value: None,
        symbol_return: None,
        benchmark_return: None,
        status,
        quality: RS1mSampleQuality::default(),
    }
}

// ──────────────────────────────────────────────
// Renderability classification
// ──────────────────────────────────────────────

#[test]
fn valid_sample_is_renderable() {
    let s = sample(RS1mSampleStatus::Valid);
    assert_eq!(s.status.render_class(), SampleRenderClass::Valid);
    assert!(s.status.is_renderable());
}

#[test]
fn pending_sample_not_renderable() {
    let a = sample(RS1mSampleStatus::PendingTrackedBar);
    let b = sample(RS1mSampleStatus::PendingBenchmarkBar);
    assert_eq!(a.status.render_class(), SampleRenderClass::Pending);
    assert_eq!(b.status.render_class(), SampleRenderClass::Pending);
    assert!(!a.status.is_renderable());
    assert!(!b.status.is_renderable());
}

#[test]
fn missing_sample_not_renderable() {
    for status in [
        RS1mSampleStatus::MissingTrackedBar,
        RS1mSampleStatus::MissingBenchmarkBar,
        RS1mSampleStatus::MissingBothBars,
        RS1mSampleStatus::OutsideSession,
    ] {
        assert_eq!(
            status.render_class(),
            SampleRenderClass::Missing,
            "{status:?}"
        );
        assert!(!status.is_renderable(), "{status:?}");
    }
}

#[test]
fn invalid_sample_not_renderable() {
    for status in [
        RS1mSampleStatus::MismatchedMinute,
        RS1mSampleStatus::InvalidTrackedBar,
        RS1mSampleStatus::InvalidBenchmarkBar,
        RS1mSampleStatus::InvalidPriorClose,
        RS1mSampleStatus::SessionBoundaryReset,
    ] {
        assert_eq!(
            status.render_class(),
            SampleRenderClass::Invalid,
            "{status:?}"
        );
        assert!(!status.is_renderable(), "{status:?}");
    }
}

// ──────────────────────────────────────────────
// Bar validation
// ──────────────────────────────────────────────

fn bar(symbol: &str, open: f64, high: f64, low: f64, close: f64, minute_ms: i64) -> OneMinuteBar {
    OneMinuteBar::try_new(
        Symbol::parse(symbol).unwrap(),
        UtcMillis::from_unix_millis(minute_ms),
        "2024-01-02",
        open,
        high,
        low,
        close,
        1,
    )
    .unwrap()
}

#[test]
fn invalid_bar_rejected() {
    // high below OHLC, low above OHLC, zero/negative price, negative volume.
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(60_000),
        "s",
        100.0,
        99.0, // high < open
        99.0,
        99.5,
        1,
    )
    .is_err());
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(60_000),
        "s",
        100.0,
        101.0,
        102.0, // low > high
        100.5,
        1,
    )
    .is_err());
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(60_000),
        "s",
        0.0,
        1.0,
        0.0,
        0.5,
        1,
    )
    .is_err());
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(60_000),
        "s",
        100.0,
        101.0,
        99.0,
        100.5,
        -1,
    )
    .is_err());
}

#[test]
fn mismatched_minute_rejected() {
    let t = bar("AAPL", 100.0, 101.0, 99.0, 100.5, 60_000);
    let b = bar("QQQ", 200.0, 201.0, 199.0, 200.5, 120_000);
    assert!(matches!(
        calculate_rs1m(&t, &b),
        Err(moo_domain::DomainError::MismatchedMinute { .. })
    ));
    // The corresponding status classifies as Invalid (not renderable).
    assert_eq!(
        RS1mSampleStatus::MismatchedMinute.render_class(),
        SampleRenderClass::Invalid
    );
}

#[test]
fn non_finite_price_rejected() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(OneMinuteBar::try_new(
            Symbol::parse("AAPL").unwrap(),
            UtcMillis::from_unix_millis(60_000),
            "s",
            bad,
            101.0,
            99.0,
            100.5,
            1,
        )
        .is_err());
    }
}

// ──────────────────────────────────────────────
// Quality metadata
// ──────────────────────────────────────────────

#[test]
fn duplicate_quality_state_stable() {
    let mut runtime = new_runtime();
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();
    let quality1 = runtime
        .rs_series(&tracked)
        .unwrap()
        .get(minute0)
        .unwrap()
        .quality;
    assert_eq!(quality1.source_kind, SampleSourceKind::LiveRollover);
    assert!(!quality1.recomputed);
    assert!(
        !quality1.replaced_previous,
        "first computation inserts fresh"
    );

    // Duplicate delivery must not change the stored sample or its quality.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let quality2 = runtime
        .rs_series(&tracked)
        .unwrap()
        .get(minute0)
        .unwrap()
        .quality;
    assert_eq!(
        quality2, quality1,
        "duplicate processing must not flip quality"
    );
    assert_eq!(runtime.health.samples_valid_total, 1);
}

#[test]
fn live_sample_quality_is_live_rollover() {
    let mut runtime = new_runtime();
    // Benchmark-first completion: both bars complete on rollover in order.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();
    let q = runtime
        .rs_series(&tracked)
        .unwrap()
        .get(minute0)
        .unwrap()
        .quality;
    assert_eq!(q.source_kind, SampleSourceKind::LiveRollover);
    assert!(!q.recomputed);
}

#[test]
fn tracked_first_sample_quality_is_also_live_rollover() {
    let mut runtime = new_runtime();
    // Tracked completes minute 0 first; the pair waits, then the benchmark
    // arrives late. The symmetric state machine makes this the normal live
    // flow, so the quality is LiveRollover (not a recompute, not a correction).
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();
    let q = runtime
        .rs_series(&tracked)
        .unwrap()
        .get(minute0)
        .unwrap()
        .quality;
    assert_eq!(q.source_kind, SampleSourceKind::LiveRollover);
    assert!(
        !q.recomputed,
        "first computation after waiting is not a recompute"
    );
}

#[test]
fn correction_sample_quality_is_correction() {
    let mut runtime = new_runtime();
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    // Corrected tracked bar → recompute with Correction quality.
    let corrected = OneMinuteBar::try_new(
        Symbol::parse_qualified("US.AAPL").unwrap(),
        UtcMillis::from_unix_millis(MIN0 as i64),
        "2024-01-02",
        150.0,
        152.0,
        150.0,
        152.0,
        100,
    )
    .unwrap();
    let _ = runtime.ingest_bar_to_session_cache(corrected).unwrap();

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();
    let q = runtime
        .rs_series(&tracked)
        .unwrap()
        .get(minute0)
        .unwrap()
        .quality;
    assert_eq!(q.source_kind, SampleSourceKind::Correction);
    assert!(
        q.recomputed,
        "correction recomputes an already-Computed pair"
    );
    assert!(q.replaced_previous, "correction replaces the stored sample");
    assert!(runtime.health.samples_from_correction_total >= 1);
    assert!(runtime.health.samples_replaced_previous_total >= 1);
}
