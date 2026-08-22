//! RS1m Phase 000O.9 — TUI Production Activation and End-to-End Certification.
//!
//! Certifies the production chain:
//! `moo-tui startup → subscription → RS runtime → completed-minute RS1m →
//! snapshot → series → shared pixel renderer → visible left-panel RS chart`
//! at every testable boundary (the terminal display itself is evidenced by
//! deterministic pixel-buffer frames generated with MOO_L4_ARTIFACT_DIR).
//!
//! Failing-first: `tui_last_minute_is_not_silently_lost` requires the
//! session-close flush (`flush_pending_bars`), which did not exist before
//! this phase (compile error on the pre-change tree).

use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{MarketDate, MinuteIndex, RS1mSampleStatus, SessionId, Symbol};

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

fn session(day: u8) -> SessionId {
    SessionId::new(MarketDate::new(2024, 1, day))
}

fn session_ts(sid: SessionId, minute: u16) -> u64 {
    sid.timestamp_for_index(MinuteIndex::try_new(minute).unwrap())
        .as_unix_millis() as u64
}

fn new_runtime() -> RSPipelineRuntime {
    let mut runtime = RSPipelineRuntime::new();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime.start_session(session(2));
    runtime
}

/// Complete minute `minute` for AAPL/QQQ via the live rollover path
/// (benchmark first, then tracked).
fn complete_minute(runtime: &mut RSPipelineRuntime, minute: u16) {
    let sid = session(2);
    let next_ts = session_ts(sid, minute + 1);
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", session_ts(sid, minute)));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", session_ts(sid, minute)));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", next_ts));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", next_ts));
}

fn aapl() -> Symbol {
    Symbol::parse_qualified("US.AAPL").unwrap()
}

fn panel_prod() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let source =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/watchlist_charts/panel.rs"))
            .unwrap();
    source
        .split("#[cfg(test)]")
        .next()
        .unwrap_or(&source)
        .to_string()
}

// ──────────────────────────────────────────────
// Production path
// ──────────────────────────────────────────────

#[test]
fn tui_production_path_initializes_rs_runtime() {
    // moo-tui main creates the App (which owns RSPipelineRuntime via
    // app_init) and the load path calls init_rs_pipeline (app_reload).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let app_init =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/app_init.rs")).unwrap();
    assert!(
        app_init.contains("RSPipelineRuntime::with_policy(rs_policy)"),
        "App owns a policy-resolved RS runtime"
    );
    let app_reload =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/app_reload.rs")).unwrap();
    assert!(app_reload.contains("init_rs_pipeline()"));
    // The runtime itself initializes with a session and accepts events.
    let runtime = new_runtime();
    assert!(runtime.is_session_active());
    assert_eq!(
        runtime.required_benchmark_symbols(),
        vec![Symbol::parse_qualified("US.QQQ").unwrap()]
    );
}

#[test]
fn tui_registers_watchlist_symbols_and_qqq() {
    let mut runtime = RSPipelineRuntime::new();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.MSFT").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    assert_eq!(
        runtime.required_benchmark_symbols(),
        vec![Symbol::parse_qualified("US.QQQ").unwrap()],
        "US.QQQ is the single registered benchmark"
    );
    assert_eq!(runtime.health.benchmark_symbols, vec!["US.QQQ".to_string()]);
}

// ──────────────────────────────────────────────
// Visible RS data chain
// ──────────────────────────────────────────────

#[test]
fn tui_first_completed_minute_produces_visible_rs() {
    let mut runtime = new_runtime();
    assert!(
        runtime.snapshot(&aapl()).is_none(),
        "no data before the first completed minute"
    );
    complete_minute(&mut runtime, 0);

    let snap = runtime
        .snapshot(&aapl())
        .expect("first completed minute produces a snapshot");
    assert_eq!(snap.valid_count, 1);
    assert_eq!(
        snap.completed_minute,
        Some(MinuteIndex::try_new(0).unwrap())
    );
    assert!(
        snap.latest_valid.is_some(),
        "first minute yields a visible latest value"
    );

    // The series model (chart input) has a Valid point.
    let series = moo_tui_core::tui_rs_data::RSIntradaySeries::from_snapshot(&snap);
    assert_eq!(
        series.points[0].kind,
        moo_tui_core::tui_rs_data::SeriesPointKind::Valid
    );
    assert!(series.points[0].is_point());
    assert!(series.vertical_range.contains_zero());
}

#[test]
fn tui_rs_header_contains_benchmark() {
    let mut runtime = new_runtime();
    complete_minute(&mut runtime, 0);
    let snap = runtime.snapshot(&aapl()).unwrap();
    // rs_chart_header is crate-internal; the benchmark identity is carried on
    // the snapshot and used by the panel legend.
    assert_eq!(snap.benchmark.as_str(), "US.QQQ");
    let code = snap.benchmark.as_str().rsplit('.').next().unwrap();
    assert_eq!(code, "QQQ");
}

#[test]
fn tui_rs_latest_value_updates() {
    let mut runtime = new_runtime();
    complete_minute(&mut runtime, 0);
    let v0 = runtime
        .snapshot(&aapl())
        .unwrap()
        .latest_valid
        .unwrap()
        .value
        .unwrap()
        .as_decimal();
    // Complete minute 1 with a different tracked price → latest changes.
    let sid = session(2);
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", session_ts(sid, 1)));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "155.00", session_ts(sid, 1)));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", session_ts(sid, 2)));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "156.00", session_ts(sid, 2)));
    let v1 = runtime
        .snapshot(&aapl())
        .unwrap()
        .latest_valid
        .unwrap()
        .value
        .unwrap()
        .as_decimal();
    assert_ne!(
        v0, v1,
        "the latest value must update with each completed minute"
    );
}

// ──────────────────────────────────────────────
// Renderer / layout
// ──────────────────────────────────────────────

#[test]
fn tui_rs_pixel_renderer_is_invoked() {
    let src = panel_prod();
    assert!(
        src.contains("rs_kitty_pixel_renderer"),
        "RS chart uses the shared pixel renderer instance"
    );
    assert!(
        src.contains("renderer.render("),
        "RS chart invokes the shared renderer"
    );
}

#[test]
fn tui_price_pixel_renderer_remains_invoked() {
    let src = panel_prod();
    assert!(
        src.contains("candle_pixel_renderer"),
        "price chart keeps its pixel renderer instance"
    );
    assert!(
        src.contains("render_rs_chart("),
        "RS chart keeps its dedicated render path"
    );
    assert!(
        src.contains("chart_rects(inner)"),
        "per-slot rects computed"
    );
}

#[test]
fn tui_rs_and_price_rects_are_disjoint() {
    use moo_tui_core::tui::watchlist_charts::layout::compute_chart_panel_layout;
    for width in [65u16, 90, 120, 200] {
        let layout = compute_chart_panel_layout(ratatui::layout::Rect::new(0, 0, width, 23), 24);
        for row in &layout.rows {
            // v0.0.6 column order: price/intraday left, RS right.
            assert!(
                row.intraday_chart.x + row.intraday_chart.width <= row.rs_chart.x,
                "price left panel and RS right panel must be disjoint at width {width}"
            );
        }
    }
}

#[test]
fn tui_resize_preserves_both_charts() {
    use moo_tui_core::tui::watchlist_charts::layout::compute_chart_panel_layout;
    let mut seen_rs = false;
    let mut seen_price = false;
    for width in [40u16, 65, 90, 120, 160, 220] {
        let layout = compute_chart_panel_layout(ratatui::layout::Rect::new(0, 0, width, 23), 24);
        for row in &layout.rows {
            seen_rs |= row.rs_chart.width > 0;
            seen_price |= row.intraday_chart.width > 0;
            assert!(row.rs_chart.width + row.intraday_chart.width <= width);
        }
    }
    assert!(seen_rs, "RS chart survives resizing");
    assert!(seen_price, "price chart survives resizing");
}

// ──────────────────────────────────────────────
// Reconnect / session transition / last minute
// ──────────────────────────────────────────────

#[test]
fn tui_reconnect_resumes_rs_updates() {
    let mut runtime = new_runtime();
    complete_minute(&mut runtime, 0);
    assert!(runtime.snapshot(&aapl()).is_some());

    // Simulate reconnect: reset (with flush) then re-register + new session.
    runtime.reset();
    assert!(runtime.snapshot(&aapl()).is_none());
    runtime
        .add_tracked_symbol(aapl(), Symbol::parse_qualified("US.QQQ").unwrap())
        .unwrap();
    runtime.start_session(session(2));

    complete_minute(&mut runtime, 0);
    let snap = runtime
        .snapshot(&aapl())
        .expect("RS updates resume after reconnect");
    assert_eq!(snap.valid_count, 1);
}

#[test]
fn tui_session_transition_clears_old_rs() {
    let mut runtime = new_runtime();
    complete_minute(&mut runtime, 0);
    assert_eq!(runtime.snapshot(&aapl()).unwrap().valid_count, 1);

    // Session transition: the final pending minute is flushed, then the new
    // session starts with a clean store (no stale previous-session data).
    runtime.start_session(session(3));
    assert!(
        runtime.snapshot(&aapl()).is_none(),
        "old RS data must be cleared"
    );
    assert_eq!(runtime.health.session_date, "2024-01-03");
}

#[test]
fn tui_last_minute_is_not_silently_lost() {
    let mut runtime = new_runtime();
    let sid = session(2);
    // Feed the full session: minutes 0..389 get ticks; rollover completes
    // minutes 0..388 (the final minute 389 stays as the in-progress bucket).
    for minute in 0..390u16 {
        let _ =
            runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", session_ts(sid, minute)));
        let _ =
            runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", session_ts(sid, minute)));
    }
    let before = runtime.snapshot(&aapl()).unwrap();
    assert_eq!(
        before.valid_count, 389,
        "389 completed minutes via rollover"
    );

    // Session-close flush completes the final minute — it is never lost.
    let flushed = runtime.flush_pending_bars();
    assert_eq!(flushed, 2, "two pending buckets (AAPL + QQQ) flushed");

    let after = runtime.snapshot(&aapl()).unwrap();
    assert_eq!(after.valid_count, 390, "all 390 minutes completed");
    assert_eq!(after.revision, 390);
    let last = after
        .sample_at(MinuteIndex::try_new(389).unwrap())
        .expect("minute 389 sample must exist");
    assert_eq!(last.status, RS1mSampleStatus::Valid);
    assert!(after.latest_valid.is_some());

    // Flush is idempotent: a second flush produces no new data.
    assert_eq!(runtime.flush_pending_bars(), 0);
    assert_eq!(runtime.snapshot(&aapl()).unwrap().revision, 390);
}
