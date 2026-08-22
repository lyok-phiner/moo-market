//! P238 — Unified redraw/invalidation lifecycle tests.
//!
//! Every test drives the real full-frame presentation path
//! (`crate::tui::render::draw`) through one persistent `Terminal` so that
//! Ratatui's double-buffer diff semantics are exercised exactly as in
//! production. No market/data events occur unless a test explicitly simulates
//! one — proving market-closed parity by construction.

use super::*;
use crate::tui::chart_view::ChartSlot;
use crate::tui::input::Action;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::model::{ChartSymbolPickerState, GroupPickerItem, GroupPickerState};
use crate::tui::render;
use ratatui::{backend::TestBackend, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn new_app() -> App {
    App::new(TuiIpcClient::new("/tmp/p238-redraw-test.sock"))
}

fn open_terminal(width: u16, height: u16) -> Terminal<TestBackend> {
    Terminal::new(TestBackend::new(width, height)).unwrap()
}

/// One complete production frame; returns the presented buffer as text.
fn draw_frame(terminal: &mut Terminal<TestBackend>, app: &App) -> String {
    terminal.draw(|frame| render::draw(frame, app)).unwrap();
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

fn group_picker(app: &mut App, groups: &[&str]) {
    app.group_picker = Some(GroupPickerState {
        items: groups
            .iter()
            .map(|name| GroupPickerItem {
                label: name.to_string(),
                group_name: name.to_string(),
            })
            .collect(),
        selected_index: 0,
        open: true,
        last_error: None,
    });
}

// ──────────────────────────────────────────────
// Case A — close with no subsequent market event
// ──────────────────────────────────────────────

#[test]
fn p238_close_popup_without_market_event_leaves_no_residue() {
    let mut app = new_app();
    let mut terminal = open_terminal(60, 20);

    let base = draw_frame(&mut terminal, &app);
    assert!(!base.contains("Watchlist Group"), "baseline must be clean");

    group_picker(&mut app, &["Tech", "Finance"]);
    let open = draw_frame(&mut terminal, &app);
    assert!(open.contains("Watchlist Group"));

    // Close state. NO market event arrives afterwards.
    if let Some(picker) = app.group_picker.as_mut() {
        picker.open = false;
    }
    let closed = draw_frame(&mut terminal, &app);
    assert!(
        !closed.contains("Watchlist Group"),
        "next full frame must erase popup cells without any data event:\n{closed}"
    );
}

#[test]
fn p238_esc_close_action_produces_clean_next_frame() {
    // Drives the real input path: Esc → Action::PickerCancel → apply().
    let mut app = new_app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    let mut terminal = open_terminal(60, 20);
    let open = draw_frame(&mut terminal, &app);
    assert!(open.contains("Load Symbol — Slot A"));

    assert!(!app.apply(Action::PickerCancel), "close must not quit");
    let closed = draw_frame(&mut terminal, &app);
    assert!(
        !closed.contains("Load Symbol"),
        "Esc close must yield a clean next frame:\n{closed}"
    );
}

#[test]
fn p238_confirm_action_produces_clean_next_frame() {
    // Enter → Action::PickerApply → apply(); zero market events.
    let mut app = new_app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("NVDA")]));
    let mut terminal = open_terminal(60, 20);
    let open = draw_frame(&mut terminal, &app);
    assert!(open.contains("Load Symbol — Slot B"));

    assert!(!app.apply(Action::PickerApply), "confirm must not quit");
    let confirmed = draw_frame(&mut terminal, &app);
    assert!(
        !confirmed.contains("Load Symbol"),
        "confirm must yield a clean next frame:\n{confirmed}"
    );
}

// ──────────────────────────────────────────────
// Case B — background update while modal is open
// ──────────────────────────────────────────────

#[test]
fn p238_background_update_cannot_overwrite_modal() {
    // Small terminal (15 rows ≤ picker max height 20): the centered modal
    // covers the bottom content rows. P238 history: the status bar was once
    // rendered AFTER overlays and corrupted the popup bottom border on every
    // data-driven redraw; SBAR-001 removed that layer entirely.
    let mut app = new_app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    let mut terminal = open_terminal(50, 15);
    let open = draw_frame(&mut terminal, &app);
    assert!(open.contains("Load Symbol — Slot A"));
    assert!(
        open.lines().last().unwrap_or("").contains('┘'),
        "popup bottom border must own its row while open:\n{open}"
    );

    // Simulate background market activity → another complete frame.
    app.publish_status(
        crate::tui::status_arbitration::UiMessageSeverity::Info,
        crate::tui::status_arbitration::UiMessageSource::System,
        "background update".into(),
    );
    let after_update = draw_frame(&mut terminal, &app);
    assert!(
        after_update.contains("Load Symbol — Slot A"),
        "modal must survive background updates:\n{after_update}"
    );
    assert!(
        after_update.lines().last().unwrap_or("").contains('┘'),
        "no base renderer may overwrite the modal region:\n{after_update}"
    );
}

#[test]
fn p238_selection_movement_renders_marker_without_market_events() {
    let mut app = new_app();
    group_picker(&mut app, &["Alpha", "Beta", "Gamma"]);
    let mut terminal = open_terminal(60, 20);
    let first = draw_frame(&mut terminal, &app);
    assert!(first.contains("> Alpha"));

    app.apply(Action::MoveDown);
    let second = draw_frame(&mut terminal, &app);
    assert!(second.contains("> Beta"), "selection moved + rendered");
    assert!(!second.contains("> Alpha"));

    app.apply(Action::MoveUp);
    let third = draw_frame(&mut terminal, &app);
    assert!(third.contains("> Alpha"));
}

// ──────────────────────────────────────────────
// Repeated lifecycle — no residue accumulation
// ──────────────────────────────────────────────

#[test]
fn p238_repeated_open_close_cycles_leave_no_residue() {
    let mut app = new_app();
    let mut terminal = open_terminal(60, 20);
    let _ = draw_frame(&mut terminal, &app);

    for cycle in 0..3 {
        group_picker(&mut app, &["Tech"]);
        let open = draw_frame(&mut terminal, &app);
        assert!(open.contains("Watchlist Group"), "cycle {cycle} open");

        if let Some(picker) = app.group_picker.as_mut() {
            picker.open = false;
        }
        let closed = draw_frame(&mut terminal, &app);
        assert!(
            !closed.contains("Watchlist Group"),
            "cycle {cycle} must close cleanly:\n{closed}"
        );
    }
}

// ──────────────────────────────────────────────
// All modals follow the same redraw contract
// ──────────────────────────────────────────────

#[test]
fn p238_chart_group_benchmark_same_close_contract() {
    // Chart symbol picker.
    let mut app = new_app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    let mut terminal = open_terminal(60, 20);
    let _ = draw_frame(&mut terminal, &app);
    app.close_chart_symbol_picker();
    assert!(!draw_frame(&mut terminal, &app).contains("Load Symbol"));

    // Group picker.
    let mut app_g = new_app();
    group_picker(&mut app_g, &["Tech"]);
    let _ = draw_frame(&mut terminal, &app_g);
    if let Some(picker) = app_g.group_picker.as_mut() {
        picker.open = false;
    }
    assert!(!draw_frame(&mut terminal, &app_g).contains("Watchlist Group"));

    // Benchmark picker (state constructed directly; close flips state only).
    let mut app_b = new_app();
    app_b.benchmark_picker = Some(crate::tui::model::BenchmarkPickerState {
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
    let _ = draw_frame(&mut terminal, &app_b);
    if let Some(picker) = app_b.benchmark_picker.as_mut() {
        picker.open = false;
    }
    let closed = draw_frame(&mut terminal, &app_b);
    assert!(
        !closed.contains("RS Benchmark for"),
        "benchmark overlay must vanish on the next complete frame:\n{closed}"
    );
}

#[test]
fn p238_overlay_render_priority_matches_input_priority() {
    // P241 supersedes stacked-overlay geometry: all popups render at one
    // authoritative image-safe placement rect, so coexisting modal states
    // occupy the same rect with the LAST rendered (benchmark, matching input
    // priority) on top. In practice only one modal can be open because each
    // consumes all keys while active.
    let mut app = new_app();
    group_picker(&mut app, &["Tech"]);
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
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    let mut terminal = open_terminal(60, 24);
    let text = draw_frame(&mut terminal, &app);
    assert!(
        text.contains("RS Benchmark Picker"),
        "topmost modal (benchmark) must be fully rendered:\n{text}"
    );
    assert!(
        !text.contains("Load Symbol — Slot A"),
        "lower modal must be strictly beneath the topmost overlay"
    );

    // Input priority agreement: with benchmark open, navigation keys are
    // consumed by the benchmark branch before the chart-symbol branch.
    let key = crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyModifiers::NONE,
    );
    assert_eq!(
        crate::tui::input::map_key_event_with_benchmark_picker(
            key, false, true, true, false, false,
        ),
        Some(Action::MoveDown),
        "topmost visible modal layer owns input"
    );
}

// ──────────────────────────────────────────────
// Resize behavior
// ──────────────────────────────────────────────

#[test]
fn p238_resize_while_modal_open_recomputes_overlay_cleanly() {
    let mut app = new_app();
    group_picker(&mut app, &["Alpha", "Beta", "Gamma", "Delta"]);
    let mut terminal = open_terminal(70, 24);
    let before = draw_frame(&mut terminal, &app);
    assert!(before.contains("Watchlist Group"));

    terminal.backend_mut().resize(40, 12);
    let resized = draw_frame(&mut terminal, &app);
    assert!(
        resized.contains("Watchlist Group"),
        "modal must be recomputed at the new size:\n{resized}"
    );
    assert!(
        resized.contains("> Alpha"),
        "modal content must survive resize:\n{resized}"
    );

    // Close after resize: base UI must be clean, no stale overlay cells.
    if let Some(picker) = app.group_picker.as_mut() {
        picker.open = false;
    }
    let closed = draw_frame(&mut terminal, &app);
    assert!(!closed.contains("Watchlist Group"));
}

#[test]
fn p238_resize_after_modal_close_produces_clean_base() {
    let mut app = new_app();
    group_picker(&mut app, &["Tech"]);
    let mut terminal = open_terminal(60, 20);
    let _ = draw_frame(&mut terminal, &app);
    if let Some(picker) = app.group_picker.as_mut() {
        picker.open = false;
    }
    let _ = draw_frame(&mut terminal, &app);

    terminal.backend_mut().resize(45, 14);
    let text = draw_frame(&mut terminal, &app);
    assert!(
        !text.contains("Watchlist Group"),
        "resize after close must not resurrect stale overlay cells:\n{text}"
    );
}
