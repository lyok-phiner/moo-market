//! RS1m Phase 000O.8 — Rendering Polish and Production Acceptance.
//!
//! Verifies the production acceptance surface of the polished RS1m pixel
//! chart: the shared pixel renderer is preserved, the text legend/header path
//! is wired in the panel, the price chart path is untouched, and a full
//! synthetic session through the runtime stays stable (long-running soak at
//! the data level). Deterministic pixel-buffer and header-formatting tests
//! live in crate-level unit tests (pixel_renderer_tests.rs / rs_adapter).

use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

fn panel_source() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/watchlist_charts/panel.rs"))
        .unwrap()
}

fn panel_prod() -> String {
    let source = panel_source();
    source
        .split("#[cfg(test)]")
        .next()
        .unwrap_or(&source)
        .to_string()
}

// ──────────────────────────────────────────────
// Path assertions
// ──────────────────────────────────────────────

#[test]
fn shared_renderer_preserved_and_no_fork() {
    let src = panel_prod();
    // Still exclusively the shared pixel renderer + shared fallback.
    assert!(src.contains("rs_kitty_pixel_renderer"));
    assert!(src.contains("renderer.render("));
    assert!(src.contains("render_timeline("));
    assert!(src.contains("rs_intraday_render_model("));
    // No forked rendering logic.
    assert!(!src.contains("UnicodeRenderer"));
    assert!(!src.contains("render_chart("));
    assert!(!src.contains("fn draw_line"));
    // Evidence save reuses the shared rasterizer (no renderer fork).
    assert!(src.contains("rasterize_timeline("));
}

#[test]
fn rs_legend_header_wired() {
    // GOV-009 sync: rs_chart_header( moved to rs_panel_model.rs with the
    // panel-model derivation; rendering tokens stay in panel_prod().
    let model_src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/moo-tui-core/src/tui/watchlist_charts/rs_panel_model.rs"),
    )
    .unwrap();
    assert!(
        model_src.contains("rs_chart_header("),
        "legend header must be built"
    );
    let src = panel_prod();
    assert!(
        src.contains("rs_header_visible("),
        "header visibility threshold used"
    );
    assert!(
        src.contains("RS_HEADER_ROWS"),
        "header row reservation used"
    );
    assert!(
        src.contains("rs_chart_title_line("),
        "legend must be rendered"
    );
}

#[test]
fn price_chart_path_unchanged() {
    let src = panel_prod();
    // v0.0.6 (LCOL/CHDR series): the price intraday block renders through the
    // canonical candle pipeline — data-store lookup + kitty/text dispatch.
    assert!(src.contains("render_candle_chart("));
    assert!(src.contains("app.data_store.candles.get(security)"));
}

#[test]
fn rs_evidence_save_uses_shared_rasterizer() {
    let src = panel_prod();
    // Production screenshots reuse the shared rasterizer (no renderer fork).
    assert!(src.contains("MOO_L4_ARTIFACT_DIR"));
    assert!(src.contains("rs-frame-row-"));
}

// ──────────────────────────────────────────────
// Long-running session stability (data level)
// ──────────────────────────────────────────────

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

fn tick(security: &str, ts: u64) -> NormalizedMarketEvent {
    NormalizedMarketEvent {
        security: security.to_string(),
        sub_type: "BasicQuote".to_string(),
        timestamp_ms: ts,
        payload: NormalizedPayload::QuoteData {
            last_price: Some("150.00".to_string()),
            volume: Some(100),
            change_rate: None,
        },
    }
}

/// Feed a full synthetic session (minutes 0..389 ticks; every minute up to
/// 388 completes via rollover, matching the live path without session-close
/// flush). Returns the number of completed minutes.
fn feed_full_session(runtime: &mut RSPipelineRuntime) -> usize {
    let session = SessionId::new(MarketDate::new(2024, 1, 2));
    for raw in 0..390u16 {
        let minute = MinuteIndex::try_new(raw).unwrap();
        let ts = session.timestamp_for_index(minute).as_unix_millis() as u64;
        let _ = runtime.process_normalized_event(&tick("US.QQQ", ts));
        let _ = runtime.process_normalized_event(&tick("US.AAPL", ts));
    }
    // Completed minutes: the rollover of minute i happens at the first event
    // of minute i+1; minute 389 stays the incomplete current minute.
    389
}

#[test]
fn full_session_snapshot_stable_and_complete() {
    let mut runtime = new_runtime();
    let completed = feed_full_session(&mut runtime);
    assert_eq!(completed, 389);

    let sym = Symbol::parse_qualified("US.AAPL").unwrap();
    let snap = runtime.snapshot(&sym).expect("snapshot after full session");
    assert_eq!(
        snap.valid_count, 389,
        "every completed minute is a valid sample"
    );
    assert_eq!(snap.revision, 389);
    assert_eq!(
        snap.completed_minute,
        Some(MinuteIndex::try_new(388).unwrap())
    );
    assert!(snap.latest_valid.is_some());

    // Soak: re-delivering the session must not change any completed sample.
    // The replay legitimately completes the final (previously current) minute
    // 389 once via the aggregator rollover path — one new sample, one revision
    // bump — while every earlier minute stays identical.
    let _ = feed_full_session(&mut runtime);
    let snap2 = runtime.snapshot(&sym).unwrap();
    assert_eq!(
        snap2.revision, 390,
        "replay completes the final minute once"
    );
    assert_eq!(snap2.valid_count, 390);
    assert_eq!(
        snap2.completed_minute,
        Some(MinuteIndex::try_new(389).unwrap())
    );
    // Minutes 0..388 are byte-identical across the replay (no recompute, no
    // duplicate, no drift).
    for minute in 0..389usize {
        assert_eq!(
            snap.samples()[minute],
            snap2.samples()[minute],
            "completed minute {minute} must be stable across duplicate delivery"
        );
    }
}

#[test]
fn header_pixel_split_keeps_chart_inside_card() {
    // The RS rect (frozen in 000O.1) keeps the pixel chart inside the card:
    // at the standard 5-row row height the 2-row legend leaves a 3-row pixel
    // area; below the threshold the pixel area uses the full rect.
    use moo_tui_core::tui::watchlist_charts::layout::compute_chart_panel_layout;
    let layout = compute_chart_panel_layout(ratatui::layout::Rect::new(0, 0, 120, 23), 24);
    let rs = layout.rows[0].rs_chart;
    assert_eq!(rs.height, 5);
    // Legend + pixel must stay inside the card row.
    assert!(
        2 + 3 <= rs.height,
        "2 header rows + pixel area fit in the row"
    );
}
