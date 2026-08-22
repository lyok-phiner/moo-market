//! RS1m Phase 000P.1 — Historical Intraday Reconstruction and After-Hours Recovery.
//!
//! Reproduces and fixes the after-hours scenario: the price chart is visible
//! from historical intraday data while the RS1m chart stays empty because it
//! only accumulated live BasicQuote bars. Historical K_1M reconstruction
//! hydrates the authoritative RSStore from completed current-session minute
//! bars with `HistoricalReconstruction` provenance, converging with the live
//! incremental path.
//!
//! Failing-first: these tests reference `RSPipelineRuntime::hydrate_historical`
//! and `SampleSourceKind::HistoricalReconstruction`, which did not exist
//! before this phase (compile error on the pre-change tree).

use moo::app::runtime::RSPipelineRuntime;
use moo_domain::{MarketDate, MinuteIndex, OneMinuteBar, SessionId, Symbol};

fn session() -> SessionId {
    SessionId::new(MarketDate::new(2024, 1, 2))
}

fn aapl() -> Symbol {
    Symbol::parse_qualified("US.AAPL").unwrap()
}

fn qqq() -> Symbol {
    Symbol::parse_qualified("US.QQQ").unwrap()
}

fn bar(symbol: &Symbol, sid: SessionId, minute: u16, open: f64, close: f64) -> OneMinuteBar {
    let idx = MinuteIndex::try_new(minute).unwrap();
    OneMinuteBar::try_new(
        symbol.clone(),
        sid.timestamp_for_index(idx),
        "2024-01-02",
        open,
        open.max(close),
        open.min(close),
        close,
        100,
    )
    .unwrap()
}

/// Build historical bars for minutes `0..=count-1` with monotonically
/// increasing closes.
fn historical_bars(
    symbol: &Symbol,
    sid: SessionId,
    count: u16,
    base_open: f64,
) -> Vec<OneMinuteBar> {
    (0..count)
        .map(|minute| {
            bar(
                symbol,
                sid,
                minute,
                base_open + f64::from(minute),
                base_open + f64::from(minute) + 1.0,
            )
        })
        .collect()
}

fn new_runtime() -> RSPipelineRuntime {
    let mut runtime = RSPipelineRuntime::new();
    runtime.add_tracked_symbol(aapl(), qqq()).unwrap();
    runtime.start_session(session());
    runtime
}

// ──────────────────────────────────────────────
// After-hours / mid-session reconstruction
// ──────────────────────────────────────────────

#[test]
fn after_hours_startup_reconstructs_rs_curve() {
    let mut runtime = new_runtime();
    // No live events: only historical bars are available.
    let tracked = historical_bars(&aapl(), session(), 120, 100.0);
    let benchmark = historical_bars(&qqq(), session(), 120, 200.0);
    let computed = runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);

    assert_eq!(computed, 120, "all aligned minutes reconstructed");
    let snap = runtime.snapshot(&aapl()).expect("after-hours snapshot");
    assert_eq!(snap.valid_count, 120);
    assert_eq!(
        snap.completed_minute,
        Some(MinuteIndex::try_new(119).unwrap())
    );
    assert!(snap.latest_valid.is_some());
    // BUGFIX-B07: the 120-point historical batch commits atomically with a
    // single public revision increment (previously one per point).
    assert_eq!(snap.revision, 1);
    // Provenance is historical reconstruction.
    let sample = snap.sample_at(MinuteIndex::try_new(0).unwrap()).unwrap();
    assert_eq!(
        sample.quality.source_kind,
        moo_domain::SampleSourceKind::HistoricalReconstruction
    );
}

#[test]
fn mid_session_startup_reconstructs_elapsed_minutes() {
    let mut runtime = new_runtime();
    let tracked = historical_bars(&aapl(), session(), 45, 100.0);
    let benchmark = historical_bars(&qqq(), session(), 45, 200.0);
    let computed = runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    assert_eq!(computed, 45);
    assert_eq!(runtime.snapshot(&aapl()).unwrap().valid_count, 45);
}

#[test]
fn restart_after_close_reconstructs_same_curve() {
    // Two fresh runtimes hydrated with identical history produce identical
    // samples (restart reproducibility).
    let a = new_runtime();
    let b = new_runtime();
    let tracked = historical_bars(&aapl(), session(), 200, 100.0);
    let benchmark = historical_bars(&qqq(), session(), 200, 200.0);
    let mut a = a;
    let mut b = b;
    a.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    b.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    let sa = a.snapshot(&aapl()).unwrap();
    let sb = b.snapshot(&aapl()).unwrap();
    assert_eq!(
        sa.samples(),
        sb.samples(),
        "restart must reconstruct the same curve"
    );
    assert_eq!(sa.revision, sb.revision);
}

// ──────────────────────────────────────────────
// Historical / live convergence and merge
// ──────────────────────────────────────────────

#[test]
fn historical_and_live_paths_produce_identical_rs_values() {
    // Live path (rollover) for minute 0, historical hydration for minute 0:
    // the frozen RS1m-v1 formula must yield the same value.
    let mut live = new_runtime();
    let mut historical = new_runtime();

    // Live: two same-minute ticks build open≠close bars (100→101, 200→201),
    // then minute-1 rollover completes minute 0.
    let sid = session();
    let _ = live.process_normalized_event(&mk_ev("US.QQQ", "200.000000", ts(sid, 0)));
    let _ = live.process_normalized_event(&mk_ev("US.QQQ", "201.000000", ts(sid, 0)));
    let _ = live.process_normalized_event(&mk_ev("US.AAPL", "100.000000", ts(sid, 0)));
    let _ = live.process_normalized_event(&mk_ev("US.AAPL", "101.000000", ts(sid, 0)));
    let _ = live.process_normalized_event(&mk_ev("US.QQQ", "201.000000", ts(sid, 1)));
    let _ = live.process_normalized_event(&mk_ev("US.AAPL", "101.000000", ts(sid, 1)));
    let live_value = live
        .snapshot(&aapl())
        .unwrap()
        .sample_at(MinuteIndex::try_new(0).unwrap())
        .unwrap()
        .value
        .unwrap()
        .as_decimal();

    let tracked = vec![bar(&aapl(), sid, 0, 100.0, 101.0)];
    let benchmark = vec![bar(&qqq(), sid, 0, 200.0, 201.0)];
    historical.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    let hist_value = historical
        .snapshot(&aapl())
        .unwrap()
        .sample_at(MinuteIndex::try_new(0).unwrap())
        .unwrap()
        .value
        .unwrap()
        .as_decimal();

    assert!(
        (live_value - hist_value).abs() < 1e-12,
        "live and historical must compute identical RS1m-v1 values"
    );
}

#[test]
fn historical_reconstruction_is_idempotent() {
    let mut runtime = new_runtime();
    let tracked = historical_bars(&aapl(), session(), 60, 100.0);
    let benchmark = historical_bars(&qqq(), session(), 60, 200.0);
    assert_eq!(
        runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark),
        60
    );
    let rev = runtime.snapshot(&aapl()).unwrap().revision;
    // Re-hydrating identical bars changes nothing.
    assert_eq!(
        runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark),
        0
    );
    assert_eq!(runtime.snapshot(&aapl()).unwrap().revision, rev);
}

#[test]
fn historical_then_live_append_preserves_series() {
    let mut runtime = new_runtime();
    let tracked = historical_bars(&aapl(), session(), 40, 100.0);
    let benchmark = historical_bars(&qqq(), session(), 40, 200.0);
    runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);

    // Live appends minutes 40..42.
    let sid = session();
    for minute in 40..43u16 {
        let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.000000", ts(sid, minute)));
        let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "100.000000", ts(sid, minute)));
    }
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.000000", ts(sid, 43)));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "101.000000", ts(sid, 43)));

    let snap = runtime.snapshot(&aapl()).unwrap();
    assert_eq!(snap.valid_count, 43, "historical 0..39 + live 40..42");
    assert!(snap.sample_at(MinuteIndex::try_new(0).unwrap()).is_some());
    assert!(snap.sample_at(MinuteIndex::try_new(42).unwrap()).is_some());
}

#[test]
fn live_correction_replaces_historical_sample() {
    let mut runtime = new_runtime();
    let tracked = vec![bar(&aapl(), session(), 0, 100.0, 101.0)];
    let benchmark = vec![bar(&qqq(), session(), 0, 200.0, 201.0)];
    runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    let _before = runtime
        .snapshot(&aapl())
        .unwrap()
        .sample_at(MinuteIndex::try_new(0).unwrap())
        .unwrap()
        .value
        .unwrap()
        .as_decimal();

    // Explicit corrected bar replaces the reconstructed sample (Correction).
    let corrected = bar(&aapl(), session(), 0, 100.0, 102.0);
    let _ = runtime.ingest_bar_to_session_cache(corrected).unwrap();
    let after_value = runtime
        .snapshot(&aapl())
        .unwrap()
        .sample_at(MinuteIndex::try_new(0).unwrap())
        .unwrap()
        .clone();
    // v2 anchored-cumulative semantics: minute 0 is the anchor, so correcting
    // its close re-anchors the series and the cumulative index stays at
    // parity; the Correction provenance still replaces the sample.
    assert!(
        (after_value.value.unwrap().as_decimal() - 1.0).abs() < 1e-9,
        "anchor-minute correction re-anchors to parity"
    );
    assert_eq!(
        after_value.quality.source_kind,
        moo_domain::SampleSourceKind::Correction,
        "correction replaces history"
    );
}

#[test]
fn missing_benchmark_minute_creates_gap() {
    let mut runtime = new_runtime();
    let tracked = historical_bars(&aapl(), session(), 10, 100.0);
    // Benchmark missing minute 5.
    let mut benchmark = historical_bars(&qqq(), session(), 10, 200.0);
    let m5 = MinuteIndex::try_new(5).unwrap();
    let sid = session();
    benchmark.retain(|b| MinuteIndex::from_session_timestamp(sid, b.minute_ts).unwrap() != m5);
    let computed = runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    assert_eq!(computed, 9, "only aligned minutes are computed");
    let snap = runtime.snapshot(&aapl()).unwrap();
    assert_eq!(snap.valid_count, 9);
    assert!(
        snap.sample_at(m5).is_none(),
        "missing benchmark minute must remain a gap"
    );
}

#[test]
fn session_transition_clears_previous_reconstruction() {
    let mut runtime = new_runtime();
    let tracked = historical_bars(&aapl(), session(), 30, 100.0);
    let benchmark = historical_bars(&qqq(), session(), 30, 200.0);
    runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    assert_eq!(runtime.snapshot(&aapl()).unwrap().valid_count, 30);

    runtime.start_session(SessionId::new(MarketDate::new(2024, 1, 3)));
    assert!(
        runtime.snapshot(&aapl()).is_none(),
        "new session starts clean"
    );
}

#[test]
fn reload_and_reconnect_rehydrate_rs_curve() {
    let mut runtime = new_runtime();
    let tracked = historical_bars(&aapl(), session(), 50, 100.0);
    let benchmark = historical_bars(&qqq(), session(), 50, 200.0);
    runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    assert_eq!(runtime.snapshot(&aapl()).unwrap().valid_count, 50);

    // Reload/reconnect: reset (flush + clear), re-register, re-hydrate.
    runtime.reset();
    runtime.add_tracked_symbol(aapl(), qqq()).unwrap();
    runtime.start_session(session());
    runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    assert_eq!(
        runtime.snapshot(&aapl()).unwrap().valid_count,
        50,
        "curve restored after reload/reconnect"
    );
}

#[test]
fn price_visible_implies_rs_reconstruction_attempted() {
    // BUGFIX-B05 clean break: the production TUI must attempt RS hydration
    // from history on the canonical startup path.  The candle fetch moved to
    // the background startup worker (`compute_rs_batch` -> `RsBatch` event
    // -> `apply_rs_batch` atomic install), so the first price chart is never
    // blocked by synchronous history IPC.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    // GOV-009 sync: apply_rs_batch moved to app_rs_pipeline.rs (GOV-005).
    let pipeline =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/app_rs_pipeline.rs"))
            .unwrap();
    assert!(
        pipeline.contains("apply_rs_batch"),
        "App must apply the RS batch on the canonical startup path"
    );
    // GOV-009 sync: init_rs_pipeline moved to app_rs_pipeline.rs with the
    // rest of the RS pipeline application layer.
    assert!(
        pipeline.contains("init_rs_pipeline"),
        "RS session init runs from the membership path"
    );
    let startup =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/startup.rs")).unwrap();
    assert!(
        startup.contains("compute_rs_batch"),
        "RS history fetch and compute run on the background startup worker"
    );
}

fn ts(sid: SessionId, minute: u16) -> u64 {
    sid.timestamp_for_index(MinuteIndex::try_new(minute).unwrap())
        .as_unix_millis() as u64
}

fn mk_ev(security: &str, price: &str, ts: u64) -> moo::normalizer::NormalizedMarketEvent {
    moo::normalizer::NormalizedMarketEvent {
        security: security.to_string(),
        sub_type: "BasicQuote".to_string(),
        timestamp_ms: ts,
        payload: moo::normalizer::NormalizedPayload::QuoteData {
            last_price: Some(price.to_string()),
            volume: Some(100),
            change_rate: None,
        },
    }
}
