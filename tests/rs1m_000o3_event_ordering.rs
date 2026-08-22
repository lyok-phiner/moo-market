//! RS1m Phase 000O.3 — Event Ordering and Late-Bar Recovery.
//!
//! The pair state machine (WaitingBoth / WaitingTracked / WaitingBenchmark /
//! Computed) makes RS1m computation independent of event arrival order:
//! - tracked-first == benchmark-first (identical samples);
//! - a late bar completes a waiting pair;
//! - duplicate event delivery is idempotent (Computed is terminal on the
//!   live path; re-processing an already-completed minute never recomputes or
//!   duplicates its sample);
//! - corrected bars (explicit direct-insert path) recompute and replace.
//!
//! The minimal failing test `tracked_first_then_benchmark_computes` was
//! authored first and failed pre-change with "AAPL series must exist after
//! both bars complete" (the tracked branch marked the pair computed before
//! the benchmark bar existed).

use moo::app::runtime::engine::PairState;
use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{
    MarketDate, MinuteIndex, OneMinuteBar, RS1mSampleStatus, SessionId, Symbol, UtcMillis,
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

/// cumulative_session_v2 stores the ANCHORED CUMULATIVE INDEX (1.0 = parity
/// at the anchor minute); minute 0 is the anchor minute → exactly 1.0.
fn expected_min0_sample() -> f64 {
    1.0
}

/// Value of the stored minute-0 AAPL sample (must exist and be Valid).
fn min0_value(runtime: &RSPipelineRuntime) -> f64 {
    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let series = runtime.rs_series(&tracked).expect("AAPL series exists");
    let sample = series
        .iter_present()
        .find(|(idx, _)| idx.value() == 0)
        .expect("minute-0 sample exists");
    assert_eq!(sample.1.status, RS1mSampleStatus::Valid);
    sample.1.value.unwrap().as_decimal()
}

fn feed_benchmark_first(runtime: &mut RSPipelineRuntime) {
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
}

// ──────────────────────────────────────────────
// Arrival-order symmetry
// ──────────────────────────────────────────────

#[test]
fn tracked_first_then_benchmark_computes() {
    let mut runtime = new_runtime();
    // Tracked completes minute 0 first.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    // Benchmark completes minute 0 later.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    assert_eq!(runtime.rs_series(&tracked).unwrap().len_present(), 1);
    assert!((min0_value(&runtime) - expected_min0_sample()).abs() < 1e-9);
    assert_eq!(runtime.health.samples_valid_total, 1);
}

#[test]
fn benchmark_first_then_tracked_computes() {
    let mut runtime = new_runtime();
    // Benchmark completes minute 0 first.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    // Tracked completes minute 0 later.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    assert_eq!(runtime.rs_series(&tracked).unwrap().len_present(), 1);
    assert!((min0_value(&runtime) - expected_min0_sample()).abs() < 1e-9);
    assert_eq!(runtime.health.samples_valid_total, 1);
}

#[test]
fn arrival_order_produces_identical_sample() {
    let mut a = new_runtime();
    let mut b = new_runtime();
    // Tracked-first.
    let _ = a.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = a.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = a.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = a.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = a.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    let _ = a.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    // Benchmark-first.
    let _ = b.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = b.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = b.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = b.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = b.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = b.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    assert_eq!(
        min0_value(&a),
        min0_value(&b),
        "arrival order must not change the sample"
    );
    assert_eq!(a.health.samples_valid_total, b.health.samples_valid_total);
}

// ──────────────────────────────────────────────
// Late-bar recovery
// ──────────────────────────────────────────────

#[test]
fn late_benchmark_recalculates_waiting_pair() {
    let mut runtime = new_runtime();
    // Tracked completes minute 0 first; benchmark bar not yet present.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let benchmark = Symbol::parse_qualified("US.QQQ").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();
    assert_eq!(
        runtime.pair_state(&tracked, &benchmark, minute0),
        Some(PairState::WaitingBenchmark),
        "pair must wait for the benchmark bar"
    );
    assert_eq!(runtime.health.samples_valid_total, 0);

    // Benchmark bar for minute 0 arrives late → waiting pair computes.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));

    assert!((min0_value(&runtime) - expected_min0_sample()).abs() < 1e-9);
    assert_eq!(
        runtime.pair_state(&tracked, &benchmark, minute0),
        Some(PairState::Computed)
    );
}

#[test]
fn late_tracked_recalculates_waiting_pair() {
    let mut runtime = new_runtime();
    // Benchmark completes minute 0 first; tracked bar not yet present.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let benchmark = Symbol::parse_qualified("US.QQQ").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();
    assert_eq!(
        runtime.pair_state(&tracked, &benchmark, minute0),
        Some(PairState::WaitingTracked),
        "pair must wait for the tracked bar"
    );
    assert_eq!(runtime.health.samples_valid_total, 0);

    // Tracked bar for minute 0 arrives late → waiting pair computes.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    assert!((min0_value(&runtime) - expected_min0_sample()).abs() < 1e-9);
    assert_eq!(
        runtime.pair_state(&tracked, &benchmark, minute0),
        Some(PairState::Computed)
    );
}

// ──────────────────────────────────────────────
// Duplicate idempotency
// ──────────────────────────────────────────────

#[test]
fn duplicate_event_is_idempotent() {
    let mut runtime = new_runtime();
    feed_benchmark_first(&mut runtime);
    let value = min0_value(&runtime);
    assert_eq!(runtime.health.samples_valid_total, 1);

    // 1. Duplicate delivery of the completing events: same-minute bucket
    //    updates only → no recompute, no counter drift, no duplicate sample.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    assert_eq!(min0_value(&runtime), value);
    assert_eq!(runtime.health.samples_valid_total, 1);
    assert_eq!(runtime.health.samples_attempted_total, 1);

    // 2. Re-processing events for the already-completed minute: Computed is
    //    terminal on the live path, so the minute-0 sample is neither
    //    recomputed nor duplicated. (Backward-timestamp re-delivery can still
    //    prematurely complete the *current* minute via the frozen aggregator
    //    rollover rule; that artifact is documented and out of 000O.3 scope.)
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let series = runtime.rs_series(&tracked).unwrap();
    let min0_count = series
        .iter_present()
        .filter(|(idx, s)| idx.value() == 0 && s.status == RS1mSampleStatus::Valid)
        .count();
    assert_eq!(min0_count, 1, "minute-0 sample must not be duplicated");
    assert!((min0_value(&runtime) - value).abs() < 1e-12);
}

// ──────────────────────────────────────────────
// Corrected bars (explicit direct-insert path)
// ──────────────────────────────────────────────

#[test]
fn corrected_tracked_bar_replaces_sample() {
    let mut runtime = new_runtime();
    feed_benchmark_first(&mut runtime);
    let original = min0_value(&runtime);

    // Corrected tracked bar for minute 0 (close 152.00 instead of 151.00).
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
    let (outcome, recomputed) = runtime.ingest_bar_to_session_cache(corrected).unwrap();
    assert_eq!(outcome.bar_insert, moo_domain::InsertOutcome::Replaced);
    let sample = recomputed
        .clone()
        .expect("corrected tracked bar must recompute the pair");
    // v2 semantics: minute 0 is the anchor; correcting its close re-anchors,
    // so the anchored index stays at parity while the sample IS recomputed.
    let expected = 1.0;
    assert!(
        recomputed.is_some(),
        "corrected bar must recompute the pair"
    );
    assert_eq!(sample.status, RS1mSampleStatus::Valid);
    assert!((sample.value.unwrap().as_decimal() - expected).abs() < 1e-9);
    assert!((min0_value(&runtime) - expected).abs() < 1e-9);
    let _ = original;

    // Re-ingesting the identical corrected bar is a no-op (idempotent).
    let corrected_again = OneMinuteBar::try_new(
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
    let (outcome2, recomputed2) = runtime
        .ingest_bar_to_session_cache(corrected_again)
        .unwrap();
    assert_eq!(outcome2.bar_insert, moo_domain::InsertOutcome::Unchanged);
    assert!(
        recomputed2.is_none(),
        "identical re-ingest must not recompute"
    );
}

#[test]
fn corrected_benchmark_bar_replaces_sample() {
    let mut runtime = new_runtime();
    feed_benchmark_first(&mut runtime);

    // Corrected benchmark bar for minute 0 (close 202.00 instead of 201.00).
    let corrected = OneMinuteBar::try_new(
        Symbol::parse_qualified("US.QQQ").unwrap(),
        UtcMillis::from_unix_millis(MIN0 as i64),
        "2024-01-02",
        200.0,
        202.0,
        199.0,
        202.0,
        100,
    )
    .unwrap();
    let (_, recomputed) = runtime.ingest_bar_to_session_cache(corrected).unwrap();
    // v2: correcting the anchor-minute benchmark close re-anchors → parity.
    let expected = 1.0;
    let sample = recomputed.expect("corrected benchmark bar must recompute the pair");
    assert!((sample.value.unwrap().as_decimal() - expected).abs() < 1e-9);
    assert!((min0_value(&runtime) - expected).abs() < 1e-9);
}

// ──────────────────────────────────────────────
// State machine and shared benchmark
// ──────────────────────────────────────────────

#[test]
fn pair_state_transitions_are_deterministic() {
    let mut runtime = new_runtime();
    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let benchmark = Symbol::parse_qualified("US.QQQ").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();
    let minute1 = MinuteIndex::try_new(1).unwrap();

    // Nothing reconciled yet.
    assert_eq!(runtime.pair_state(&tracked, &benchmark, minute0), None);

    // Tracked completes minute 0 → WaitingBenchmark; minute 1 untouched.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    assert_eq!(
        runtime.pair_state(&tracked, &benchmark, minute0),
        Some(PairState::WaitingBenchmark)
    );
    assert_eq!(runtime.pair_state(&tracked, &benchmark, minute1), None);

    // Benchmark completes minute 0 → Computed; minute 1 still unreconciled
    // (nothing completed minute 1 yet).
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    assert_eq!(
        runtime.pair_state(&tracked, &benchmark, minute0),
        Some(PairState::Computed)
    );
    assert_eq!(runtime.pair_state(&tracked, &benchmark, minute1), None);
}

#[test]
fn benchmark_shared_across_symbols_recovers_both() {
    let mut runtime = new_runtime();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.MSFT").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    let aapl = Symbol::parse_qualified("US.AAPL").unwrap();
    let msft = Symbol::parse_qualified("US.MSFT").unwrap();
    let benchmark = Symbol::parse_qualified("US.QQQ").unwrap();
    let minute0 = MinuteIndex::try_new(0).unwrap();

    // MSFT tracked-first completes minute 0; AAPL has no bars yet.
    let _ = runtime.process_normalized_event(&mk_ev("US.MSFT", "100.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.MSFT", "101.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.MSFT", "101.50", MIN1));

    // One benchmark bar serves both tracked symbols; AAPL waits for its bar.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));

    let msft_series = runtime.rs_series(&msft).unwrap();
    assert_eq!(msft_series.len_present(), 1);
    let msft_expected = 1.0;
    assert!(
        (msft_series
            .iter_present()
            .next()
            .unwrap()
            .1
            .value
            .unwrap()
            .as_decimal()
            - msft_expected)
            .abs()
            < 1e-9
    );
    assert_eq!(
        runtime.pair_state(&msft, &benchmark, minute0),
        Some(PairState::Computed)
    );
    assert_eq!(
        runtime.pair_state(&aapl, &benchmark, minute0),
        Some(PairState::WaitingTracked)
    );
    assert!(runtime
        .rs_series(&aapl)
        .is_none_or(|s| s.len_present() == 0));

    // AAPL bars arrive late → its waiting pair completes from the same
    // benchmark bar (late-tracked recovery for the second symbol).
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    assert_eq!(
        runtime.pair_state(&aapl, &benchmark, minute0),
        Some(PairState::Computed)
    );
    assert_eq!(runtime.health.samples_valid_total, 2);
    assert!((min0_value(&runtime) - expected_min0_sample()).abs() < 1e-9);
}
