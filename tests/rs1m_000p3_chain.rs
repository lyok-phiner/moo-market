//! RS1m Phase 000P.3 — Live Runtime Trace and First-Broken-Stage Diagnosis.
//!
//! The authoritative first-broken-stage identification requires a real
//! OpenD/daemon TUI run (this environment cannot execute it); this target
//! locks the diagnostic infrastructure that makes that identification a
//! single `MOO_RS_TRACE=1` run, and provides the deterministic in-repo stage
//! table for the production chain.
//!
//! The trace must expose every stage of:
//! startup → IPC → watchlist → RS runtime init → registration → candle
//! request/response → conversion → alignment → computation → store →
//! snapshot → series → render model → panel geometry → renderer → visible.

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

/// Full production chain with non-zero values at every stage the runtime owns.
#[test]
fn live_chain_stage_table_has_non_zero_values() {
    let mut runtime = RSPipelineRuntime::new();
    runtime.add_tracked_symbol(aapl(), qqq()).unwrap();
    runtime.start_session(session());

    // Stage: historical candle request → conversion → alignment → computation
    // (production-equivalent: candles converted to bars, then hydrate_historical).
    let tracked: Vec<OneMinuteBar> = (0..30)
        .map(|m| {
            bar(
                &aapl(),
                session(),
                m,
                100.0 + f64::from(m),
                101.0 + f64::from(m),
            )
        })
        .collect();
    let benchmark: Vec<OneMinuteBar> = (0..30)
        .map(|m| {
            bar(
                &qqq(),
                session(),
                m,
                200.0 + f64::from(m),
                201.0 + f64::from(m),
            )
        })
        .collect();
    let computed = runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &benchmark);
    assert_eq!(computed, 30, "computed_sample_count");

    // Stage: store / snapshot / series.
    let snap = runtime.snapshot(&aapl()).expect("snapshot_exists=true");
    assert_eq!(snap.valid_count, 30, "snapshot_valid_count");
    // BUGFIX-B07: the 30-point historical batch commits atomically with a
    // single public revision increment.
    assert_eq!(snap.revision, 1, "store_revision");
    let series = moo_tui_core::tui_rs_data::RSIntradaySeries::from_snapshot(&snap);
    let valid_points = series.points.iter().filter(|p| p.is_point()).count();
    assert_eq!(valid_points, 30, "series_valid_points");
    assert!(series.vertical_range.contains_zero(), "zero axis present");
    assert_eq!(
        series.points[0].kind,
        moo_tui_core::tui_rs_data::SeriesPointKind::Valid,
        "first point is a valid sample"
    );

    // Stage: health counters.
    assert_eq!(runtime.health.reconstructed_minutes_total, 30);
    assert_eq!(runtime.health.samples_valid_total, 30);
}

#[test]
fn trace_fields_cover_all_chain_stages() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = [
        "src/app/runtime/engine.rs",
        "src/app/runtime/pipeline.rs",
        "src/app/runtime/hydration.rs",
        "crates/moo-tui-core/src/tui/app.rs",
        "crates/moo-tui-core/src/tui/app_rs_pipeline.rs",
        "crates/moo-tui-core/src/tui/startup.rs",
        "crates/moo-tui-core/src/tui/watchlist_charts/panel.rs",
    ];
    let source: String = files
        .iter()
        .map(|f| std::fs::read_to_string(root.join(f)).unwrap())
        .collect::<Vec<_>>()
        .join("\n");

    for stage in [
        // runtime + registration
        "runtime_init",
        "symbol_registered",
        // event / rollover / pair / sample
        "minute_rollover",
        "pair_waiting",
        "pair_compute",
        // hydration (candle request/response → conversion)
        "hydrate_fetch_failed",
        "hydrate_fetched",
        "candle_response_dates",
        "candles_rejected",
        "hydrate_reconstructed",
        "rs_chain_probe",
        "hydration_completed",
        // snapshot / series / panel / renderer — v0.0.6: the cumulative_v2
        // rebuild and per-slot dispatch replaced the old renderer-stage labels.
        "snapshot_built",
        "P241_CHART_RENDER kind=rs",
    ] {
        assert!(
            source.contains(stage),
            "trace stage {stage} must be emitted in production code"
        );
    }
}

#[test]
fn renderer_invocations_are_counted() {
    // The panel counts every RS renderer invocation (read-only Cell counter),
    // so the trace can report renderer_invocations without a mutable borrow.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let panel =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/watchlist_charts/panel.rs"))
            .unwrap();
    assert!(panel.contains("renderer_invocations_total"));
    let health = std::fs::read_to_string(root.join("src/app/runtime/rs_health.rs")).unwrap();
    assert!(health.contains("renderer_invocations_total"));
    // The health snapshot exposes it for the probe.
    assert!(health.contains("renderer_invocations_total="));
}
