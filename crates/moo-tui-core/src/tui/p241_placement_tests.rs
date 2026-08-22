//! P241 — geometric elimination of modal/image overlap.
//!
//! Invariant: opening any popup must not change the rendered candle or RS
//! charts. Popups are placed in a region disjoint from all chart image rects
//! in normal supported layouts; undersized terminals use an explicit atomic
//! modal-takeover screen.

use super::{app_test_fixtures::*, *};
use crate::tui::chart_view::ChartSlot;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::modal_geometry::{
    chart_image_exclusion_rects, modal_placement, ModalKind, ModalPlacementMode,
};
use crate::tui::model::ChartSymbolPickerState;
use crate::tui::render;
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn new_app() -> App {
    App::new(TuiIpcClient::new("/tmp/p241-placement-test.sock"))
}

/// Loaded dashboard app (charts rendered).
fn loaded_app() -> App {
    let mut app = new_app();
    app.apply_load_result(Ok(load_result(&["AAPL", "MSFT"], None, true)), None);
    app
}

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    let buf = terminal.backend().buffer().clone();
    let mut text = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            text.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
        }
        text.push('\n');
    }
    text
}

// ──────────────────────────────────────────────
// Authoritative image exclusion map (§4)
// ──────────────────────────────────────────────

#[test]
fn p241_exclusion_map_covers_charts_column_on_loaded_dashboard() {
    let app = loaded_app();
    let area = Rect::new(0, 0, 160, 30);
    let exclusions = chart_image_exclusion_rects(&app, area);
    assert_eq!(exclusions.len(), 1, "one conservative charts-column rect");

    // Must match the shared layout arithmetic: the stacked
    // Watchlist/Breadth/Benchmark column precedes the charts area (LCOL-001).
    let (_, charts) = crate::tui::render::render_layout::stack_split(area);
    assert_eq!(exclusions[0].x, charts.x);
    assert_eq!(exclusions[0].width, charts.width);
    // Conservatively full-height.
    assert_eq!(exclusions[0].height, area.height);

    // The popup strip left of the exclusion fits the chart-symbol picker and
    // group picker; the benchmark picker uses its own smaller threshold.
    assert!(charts.x >= 24, "chart symbol picker minimum width must fit");
}

#[test]
fn p241_exclusion_map_empty_when_charts_not_rendered() {
    let area = Rect::new(0, 0, 160, 30);

    // Loading state — no charts.
    let app = new_app();
    assert!(chart_image_exclusion_rects(&app, area).is_empty());

    // Help open — main content replaced by help text.
    let mut app = loaded_app();
    app.show_help = true;
    assert!(chart_image_exclusion_rects(&app, area).is_empty());
}

// ──────────────────────────────────────────────
// Placement invariant: no overlap in normal layouts (§15.1–13)
// ──────────────────────────────────────────────

#[test]
fn p241_all_popups_avoid_image_rects_across_supported_sizes() {
    for width in [60u16, 80, 100, 120, 160, 200] {
        for height in [20u16, 24, 30, 40] {
            let app = loaded_app();
            let area = Rect::new(0, 0, width, height);
            let exclusions = chart_image_exclusion_rects(&app, area);
            for kind in [
                ModalKind::Group,
                ModalKind::Benchmark,
                ModalKind::ChartSymbol,
            ] {
                let placement = modal_placement(kind, area, &exclusions);
                if placement.mode == ModalPlacementMode::Overlay {
                    for image in &exclusions {
                        assert_eq!(
                            placement.rect.intersection(*image).area(),
                            0,
                            "{kind:?} popup at {width}x{height} must not intersect image rect"
                        );
                    }
                    assert!(placement.rect.right() <= area.right());
                    assert!(placement.rect.bottom() <= area.bottom());
                } else {
                    // Takeover only allowed on genuinely undersized terminals.
                    assert!(
                        width < 58 || height < 10,
                        "takeover at {width}x{height} for {kind:?} would violate the normal-layout invariant"
                    );
                }
            }
        }
    }
}

#[test]
fn p241_popup_placement_stable_across_frames_and_market_updates() {
    let app = loaded_app();
    let area = Rect::new(0, 0, 160, 30);
    let exclusions = chart_image_exclusion_rects(&app, area);

    let first = modal_placement(ModalKind::Benchmark, area, &exclusions);
    for _ in 0..5 {
        assert_eq!(
            modal_placement(ModalKind::Benchmark, area, &exclusions),
            first
        );
    }

    // Market-data-only state changes must not move the popup: placement is a
    // pure function of geometry, so simulate by asserting equality after
    // unrelated visible-state mutation.
    let mut app_with_quote = loaded_app();
    app_with_quote.publish_status(
        crate::tui::status_arbitration::UiMessageSeverity::Info,
        crate::tui::status_arbitration::UiMessageSource::System,
        "tick".into(),
    );
    let exclusions_after = chart_image_exclusion_rects(&app_with_quote, area);
    assert_eq!(exclusions, exclusions_after);
    assert_eq!(
        modal_placement(ModalKind::Benchmark, area, &exclusions_after),
        first
    );
}

// ──────────────────────────────────────────────
// Charts render unchanged while popup is open (§9)
// ──────────────────────────────────────────────

#[test]
fn p241_overlay_popup_keeps_chart_widgets_rendered() {
    let mut app = loaded_app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(
        ChartSlot::A,
        &[sec("AAPL"), sec("MSFT")],
    ));

    // Baseline without popup.
    let baseline_app = loaded_app();
    let mut terminal = Terminal::new(TestBackend::new(110, 30)).unwrap();
    terminal
        .draw(|frame| render::draw(frame, &baseline_app))
        .unwrap();
    let base_text = buffer_text(&terminal);
    assert!(
        base_text.contains("[A ] US.AAPL"),
        "slot A title in baseline"
    );
    assert!(
        base_text.contains("[B ] US.MSFT"),
        "slot B title in baseline"
    );

    // With popup open: chart slot widgets still render (titles present).
    let mut terminal = Terminal::new(TestBackend::new(110, 30)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let text = buffer_text(&terminal);
    assert!(text.contains("Load Symbol — Slot A"), "popup rendered");
    assert!(
        text.contains("[A ] US.AAPL") && text.contains("[B ] US.MSFT"),
        "chart slots must remain rendered while the popup is open:\n{text}"
    );

    // Popup rect is inside the left free region; slot titles are untouched by
    // the overlay because their x-range lies right of the popup.
}

#[test]
fn p241_takeover_renders_atomic_modal_screen() {
    // 50x20: breadth hidden, watchlist column 30 wide → benchmark picker
    // (min 34) cannot fit outside the image region → explicit takeover.
    let mut app = loaded_app();
    app.benchmark_picker = Some(crate::tui::model::BenchmarkPickerState {
        symbol: "US.GTLB".into(),
        target_slot: ChartSlot::A,
        effective: "SPY".into(),
        source: "default".into(),
        default_benchmark: "SPY".into(),
        items: Vec::new(),
        selected_index: 0,
        open: true,
        last_error: None,
    });
    let mut terminal = Terminal::new(TestBackend::new(50, 20)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();

    let text = buffer_text(&terminal);
    assert!(
        text.contains("RS Benchmark Picker"),
        "takeover screen must render the popup completely:\n{text}"
    );
    assert!(
        !text.contains("Watchlist"),
        "atomic takeover must not render partial base UI (chart/watchlist panels absent):\n{text}"
    );
}

#[test]
fn p241_close_restores_full_layout_after_takeover() {
    let mut app = loaded_app();
    app.benchmark_picker = Some(crate::tui::model::BenchmarkPickerState {
        symbol: "US.GTLB".into(),
        target_slot: ChartSlot::A,
        effective: "SPY".into(),
        source: "default".into(),
        default_benchmark: "SPY".into(),
        items: Vec::new(),
        selected_index: 0,
        open: true,
        last_error: None,
    });
    let mut terminal = Terminal::new(TestBackend::new(50, 20)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();

    if let Some(picker) = app.benchmark_picker.as_mut() {
        picker.open = false;
    }
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let text = buffer_text(&terminal);
    assert!(
        !text.contains("RS Benchmark Picker"),
        "popup gone after close"
    );
    assert!(
        text.contains("[A ] US"),
        "full chart layout restored in one complete frame:\n{text}"
    );
}
