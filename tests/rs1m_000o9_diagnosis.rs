//! RS1m Phase 000O.9-diagnosis — Missing-Curve Production Diagnosis.
//!
//! Reproduces the observed production failure ("price chart visible,
//! benchmark available, RS curve absent") deterministically and proves that
//! the stage-by-stage diagnostic (MOO_RS_TRACE=1 + tracked/benchmark event
//! counters) pinpoints the exact stage where RS1m data stops.
//!
//! Failing-first: `rs_diagnostic_counters_distinguish_tracked_and_benchmark_events`
//! requires the tracked/benchmark event counters, which did not exist before
//! this phase (compile error on the pre-change tree).

use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

const SESSION_TS_0: u64 = 1_704_205_800_000; // 2024-01-02 09:30 ET
const SESSION_TS_1: u64 = 1_704_205_860_000; // 2024-01-02 09:31 ET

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

fn aapl() -> Symbol {
    Symbol::parse_qualified("US.AAPL").unwrap()
}

// ──────────────────────────────────────────────
// Diagnostic counters
// ──────────────────────────────────────────────

#[test]
fn rs_diagnostic_counters_distinguish_tracked_and_benchmark_events() {
    let mut runtime = new_runtime();
    // Benchmark-only events (as happens when the tracked BasicQuote lease is
    // missing): the counters must distinguish tracked starvation from
    // benchmark availability.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", SESSION_TS_1));

    assert_eq!(runtime.health.benchmark_events_total, 2);
    assert_eq!(
        runtime.health.tracked_events_total, 0,
        "tracked starvation is explicit"
    );
    assert_eq!(runtime.health.events_by_symbol.get("US.QQQ"), Some(&2));

    // Once tracked events flow, the counters reflect them.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", SESSION_TS_1));
    assert_eq!(runtime.health.tracked_events_total, 2);
    assert_eq!(runtime.health.benchmark_events_total, 2);
}

// ──────────────────────────────────────────────
// Reproduction: price visible / benchmark available / RS absent
// ──────────────────────────────────────────────

#[test]
fn reproduction_tracked_starvation_detected() {
    let mut runtime = new_runtime();

    // Feed a full minute of BENCHMARK events only — the exact condition when
    // the tracked watchlist symbol has no BasicQuote lease (the daemon grants
    // watchlist BasicQuote only when the market session state is Open).
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", SESSION_TS_1));

    // Benchmark data is available…
    assert!(runtime.health.benchmark_events_total > 0);
    assert_eq!(runtime.health.events_by_symbol.get("US.QQQ"), Some(&3));
    // …but no tracked events reach the RS runtime…
    assert_eq!(runtime.health.tracked_events_total, 0);
    // …so no completed tracked bar, no sample, no snapshot, no curve.
    assert_eq!(runtime.health.samples_valid_total, 0);
    assert!(
        runtime.snapshot(&aapl()).is_none(),
        "no RS snapshot under tracked starvation"
    );
    let bench = Symbol::parse_qualified("US.QQQ").unwrap();
    assert_eq!(
        runtime.pair_state(&aapl(), &bench, MinuteIndex::try_new(0).unwrap()),
        Some(moo::app::runtime::engine::PairState::WaitingTracked),
        "pair is stuck waiting for the tracked bar"
    );

    // Once tracked events flow, the same runtime produces a visible curve.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", SESSION_TS_1));
    let snap = runtime
        .snapshot(&aapl())
        .expect("curve appears once tracked events flow");
    assert_eq!(snap.valid_count, 1);
}

#[test]
fn reproduction_full_chain_produces_curve_stages() {
    let mut runtime = new_runtime();
    // Tracked and benchmark events for minute 0, then minute-1 rollover.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", SESSION_TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", SESSION_TS_1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", SESSION_TS_1));

    // Every chain stage is non-empty.
    assert!(runtime.health.tracked_events_total > 0);
    assert!(runtime.health.benchmark_events_total > 0);
    assert!(runtime.health.samples_valid_total > 0);
    let snap = runtime.snapshot(&aapl()).expect("snapshot");
    assert_eq!(snap.valid_count, 1);
    assert!(snap.latest_valid.is_some());
    let series = moo_tui_core::tui_rs_data::RSIntradaySeries::from_snapshot(&snap);
    assert!(
        series.points.iter().any(|p| p.is_point()),
        "series has a valid point"
    );
}

// ──────────────────────────────────────────────
// Trace wiring
// ──────────────────────────────────────────────

#[test]
fn rs_trace_wired_at_all_stages() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let pipeline = std::fs::read_to_string(root.join("src/app/runtime/pipeline.rs")).unwrap();
    let engine = std::fs::read_to_string(root.join("src/app/runtime/engine.rs")).unwrap();
    let panel =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/watchlist_charts/panel.rs"))
            .unwrap();
    let trace_mod = std::fs::read_to_string(root.join("src/app/runtime/rs_trace.rs")).unwrap();

    assert!(trace_mod.contains("MOO_RS_TRACE"), "env gate");
    // Stage labels used by the production trace.
    // v0.0.6: the cumulative_session_v2 rebuild replaced the per-sample
    // store/geometry/renderer trace stages; renderer selection is traced by
    // the P241_CHART_RENDER records in the panel.
    for stage in [
        "runtime_init",
        "symbol_registered",
        "minute_rollover",
        "pair_waiting",
        "pair_compute",
        "snapshot_built",
        "P241_CHART_RENDER kind=rs",
    ] {
        let wired = pipeline.contains(stage) || engine.contains(stage) || panel.contains(stage);
        assert!(wired, "stage {stage} must be traced");
    }
}

#[test]
fn subscription_verification_covers_benchmark() {
    // With the default daemon core_symbols (always subscribed), the required
    // RS benchmark US.QQQ is verified present (000O.2 contract).
    let required = vec![Symbol::parse_qualified("US.QQQ").unwrap()];
    let subscribed = vec![
        moo::Security::new(moo::Market::Us, "SPY"),
        moo::Security::new(moo::Market::Us, "QQQ"),
        moo::Security::new(moo::Market::Us, "IWM"),
        moo::Security::new(moo::Market::Us, "IWB"),
    ];
    assert!(
        moo::api::helpers::missing_benchmark_securities(&required, &subscribed).is_empty(),
        "US.QQQ is in the default core_symbols feed set"
    );
}
