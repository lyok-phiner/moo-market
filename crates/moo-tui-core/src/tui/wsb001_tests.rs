//! WSB-001 — Watchlist Enter binds the selected canonical Security to Chart
//! Slot B through the canonical Slot B transition path.
//!
//! Covers: key routing precedence, selected-identity, Slot-B-only mutation,
//! same-symbol dedup, resource-lifecycle equivalence with the canonical
//! picker path, and CHDR title regression.

use super::*;
use crate::tui::chart_view::ChartSlot;
use crate::tui::input::{map_key_event, map_key_event_with_benchmark_picker, Action};
use crate::tui::ipc::TuiIpcClient;
use crate::tui::model::{
    DataState, LiveRowState, LoadedViewModel, SelectedSymbolDetail, StatusSummary,
    WatchlistTableRow,
};
use crate::tui::render;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn app_with_rows(symbols: &[&str]) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/wsb001-test.sock"));
    app.apply_load_result(
        Ok(crate::tui::app::app_test_fixtures::load_result(
            symbols, None, true,
        )),
        None,
    );
    app
}

fn loaded_app_with_quotes(rows: &[(&str, &str, &str)]) -> App {
    // rows: (symbol, last, change_rate)
    let mut app = App::new(TuiIpcClient::new("/tmp/wsb001-chdr.sock"));
    let rows: Vec<WatchlistTableRow> = rows
        .iter()
        .map(|(sym, last, change)| WatchlistTableRow {
            security: sec(sym),
            symbol: (*sym).into(),
            last: (*last).into(),
            change: "-".into(),
            change_rate: (*change).into(),
            snapshot_source: "live".into(),
            min3: "-".into(),
            min15: "-".into(),
            min60: "-".into(),
            errors: "-".into(),
            live_state: LiveRowState::Live,
            rolling_3m_pct: None,
        })
        .collect();
    let details: Vec<SelectedSymbolDetail> = rows
        .iter()
        .map(|row| SelectedSymbolDetail {
            security: row.security.clone(),
            symbol: row.symbol.clone(),
            name: row.symbol.clone(),
            snapshot: "live".into(),
            snapshot_source: "live".into(),
            last: row.last.clone(),
            change: row.change.clone(),
            change_rate: row.change_rate.clone(),
            open: "-".into(),
            high: "-".into(),
            low: "-".into(),
            prev_close: "-".into(),
            volume: "-".into(),
            turnover: "-".into(),
            turnover_rate: "-".into(),
            amplitude: "-".into(),
            updated_at: "-".into(),
            candles: Vec::new(),
            errors: vec![],
        })
        .collect();
    app.state = ScreenState::Loaded {
        model: LoadedViewModel {
            membership_generation: Some(1),
            rows,
            details,
            status: StatusSummary {
                connection: String::new(),
                subscription_count: String::new(),
                subscriber_count: String::new(),
                startup_feed: String::new(),
                last_refresh: String::new(),
            },
            data_state: DataState::Ok,
            empty_message: None,
        },
        last_error: None,
    };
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

fn draw(app: &App, w: u16, h: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|frame| render::draw(frame, app)).unwrap();
    buffer_text(&terminal)
}

// ────────────────────────────────────────────────
// Key routing (tests 1–7)
// ────────────────────────────────────────────────

#[test]
fn watchlist_enter_binds_selected_to_slot_b_only() {
    let mut app = app_with_rows(&["AAPL", "NVDA", "MSFT"]);
    // After load with selection 0: A=AAPL, B=NVDA.
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("NVDA")));
    app.watchlist_context.move_active_to(2, 3);

    app.apply(Action::Enter);

    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("MSFT")));
    // Slot A unchanged (test 2).
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
    // Active-slot semantics unchanged: canonical direct Slot B switch does
    // not move the active slot.
    assert_eq!(app.chart_view.active(), ChartSlot::A);
    // Watchlist selection unchanged (test 3).
    assert_eq!(app.selected(), 2);
    // Scroll/selection state stable (test 4).
    assert_eq!(app.detail_scroll().offset, 0);
    // No page navigation happened.
    assert_eq!(app.page, TuiPage::Dashboard);
}

#[test]
fn enter_in_group_tabs_context_does_not_rebind_slot_b() {
    let mut app = app_with_rows(&["AAPL", "NVDA"]);
    let before = app.chart_view.clone();
    app.apply(Action::FocusWatchlistPanel); // toggle to group-tabs focus
    assert!(app.visible_groups_focused());
    app.apply(Action::Enter); // activates group, must not bind Slot B
    assert_eq!(app.chart_view, before);
}

#[test]
fn manual_add_and_pickers_own_enter_not_watchlist_binding() {
    // Input-mapping level: each modal surface owns Enter.
    assert_eq!(
        map_key_event(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            false,
            false,
            true
        ),
        Some(Action::ManualAddSubmit),
        "manual add owns Enter"
    );
    assert_eq!(
        map_key_event(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            true,
            false,
            false
        ),
        Some(Action::PickerApply),
        "group picker owns Enter"
    );
    assert_eq!(
        map_key_event_with_benchmark_picker(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            false,
            true,
            false,
            false,
            false,
        ),
        Some(Action::PickerApply),
        "benchmark picker owns Enter"
    );
    assert_eq!(
        map_key_event_with_benchmark_picker(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            false,
            false,
            true,
            false,
            false,
        ),
        Some(Action::PickerApply),
        "chart symbol picker owns Enter"
    );

    // Apply-level defensive routing: open chart picker swallows Enter without
    // touching Slot B.
    let mut app = app_with_rows(&["AAPL", "NVDA"]);
    let before = app.chart_view.clone();
    app.main_panel_focus = MainPanelFocus::ChartArea;
    app.apply(Action::Enter); // opens picker for active slot
    assert!(app.chart_symbol_picker_open());
    app.main_panel_focus = MainPanelFocus::Watchlist;
    app.watchlist_context.move_active_to(1, 2);
    app.apply(Action::Enter); // consumed by open picker branch, no binding
    assert_eq!(app.chart_view, before);
}

#[test]
fn enter_without_valid_selected_row_is_safe_noop() {
    let mut app = app_with_rows(&[]);
    assert_eq!(app.selected_row_security(), None);
    app.chart_view.set_security_for(ChartSlot::B, sec("QQQ"));
    app.apply(Action::Enter);
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("QQQ")));
}

// ────────────────────────────────────────────────
// Selected identity (tests 8–10)
// ────────────────────────────────────────────────

#[test]
fn scrolled_watchlist_binds_canonical_security_of_selected_row() {
    let symbols: Vec<&str> = (0..12)
        .map(|i| Box::leak(format!("S{i:02}").into_boxed_str()) as &str)
        .collect();
    let mut app = app_with_rows(&symbols);
    app.watchlist_context.move_active_to(11, 12);
    app.apply(Action::Enter);
    let expected = app.visible_rows()[11].security.clone();
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&expected));
    assert_eq!(expected, sec("S11"), "identity is canonical Security");
}

#[test]
fn membership_change_then_enter_binds_current_selected_row() {
    let mut app = app_with_rows(&["AAA", "BBB", "CCC"]);
    // Membership shrinks; selection clamps and bindings reconcile first.
    app.apply_load_result(
        Ok(crate::tui::app::app_test_fixtures::load_result(
            &["CCC", "DDD"],
            None,
            true,
        )),
        None,
    );
    let selected_security = app.selected_row_security().expect("valid row");
    app.apply(Action::Enter);
    assert_eq!(
        app.chart_view.security(ChartSlot::B),
        Some(&selected_security),
        "binds current selected row after membership change"
    );
}

// ────────────────────────────────────────────────
// Slot lifecycle / dedup / equivalence (tests 11–16, 26–27)
// ────────────────────────────────────────────────

#[test]
fn same_symbol_enter_is_true_noop() {
    let mut app = app_with_rows(&["AAPL", "NVDA"]);
    // Selection 0 → AAPL; B is already NVDA. Select NVDA.
    app.watchlist_context.move_active_to(1, 2);
    let generation_before = app.candle_universe.generation;
    let universe_before = app.candle_universe.clone();
    let view_before = app.chart_view.clone();

    app.apply(Action::Enter); // B already == NVDA

    assert_eq!(
        app.candle_universe.generation, generation_before,
        "no revision churn"
    );
    assert_eq!(
        app.candle_universe.symbols, universe_before.symbols,
        "no universe diff"
    );
    assert_eq!(app.chart_view, view_before, "no chart reset");
}

#[test]
fn watchlist_member_already_in_candle_universe_creates_no_new_resources() {
    let mut app = app_with_rows(&["AAPL", "NVDA", "MSFT"]);
    // Prime the universe so every watchlist member already holds its candle
    // resources; a Slot B rebinding within the watchlist must then acquire
    // nothing new.
    app.reconcile_candle_universe();
    let universe_before = app.candle_universe.clone();
    app.watchlist_context.move_active_to(2, 3);
    app.apply(Action::Enter);
    assert_eq!(
        app.candle_universe.symbols, universe_before.symbols,
        "watchlist member binding dedups through existing universe ownership"
    );
    assert_eq!(app.candle_universe.generation, universe_before.generation);
}

#[test]
fn enter_matches_canonical_direct_slot_b_switch_final_state() {
    // Same starting point, two paths: Watchlist Enter vs canonical picker
    // apply (`set_security_for` + reconcile). Final state must be identical.
    let symbols = ["AAPL", "NVDA", "MSFT"];
    let mut via_enter = app_with_rows(&symbols);
    via_enter.watchlist_context.move_active_to(2, 3);
    via_enter.apply(Action::Enter);

    let mut via_canonical = app_with_rows(&symbols);
    via_canonical
        .chart_view
        .set_security_for(ChartSlot::B, sec("MSFT"));
    via_canonical.reconcile_candle_universe();

    assert_eq!(via_enter.chart_view, via_canonical.chart_view);
    assert_eq!(
        via_enter.candle_universe.symbols,
        via_canonical.candle_universe.symbols
    );
    assert_eq!(
        via_enter.candle_universe.generation,
        via_canonical.candle_universe.generation
    );
    // Slot A untouched on both paths.
    assert_eq!(
        via_enter.chart_view.security(ChartSlot::A),
        Some(&sec("AAPL"))
    );
    assert_eq!(
        via_canonical.chart_view.security(ChartSlot::A),
        Some(&sec("AAPL"))
    );
}

#[test]
fn duplicate_symbol_across_a_and_b_is_permitted() {
    let mut app = app_with_rows(&["AAPL", "NVDA"]);
    app.watchlist_context.move_active_to(0, 2); // AAPL already in A
    app.apply(Action::Enter);
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("AAPL")));
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
}

// ────────────────────────────────────────────────
// CHDR regression (tests 20–24)
// ────────────────────────────────────────────────

/// Extract the two chart-slot title segments from the drawn buffer
/// (same technique as CHDR-001 tests, so Watchlist row values cannot
/// contaminate the assertions).
fn slot_segments(text: &str) -> (String, String) {
    let row = text
        .lines()
        .find(|l| l.contains("US.SPY") && l.contains("US.BBB"))
        .unwrap_or_else(|| {
            text.lines()
                .find(|l| l.contains("US.SPY") && l.contains("US.CCC"))
                .expect("chart title row")
        });
    let from_chart: String = row.chars().skip_while(|&c| c != '\u{250c}').collect();
    let mut parts = from_chart.split("\u{2510} \u{250c}");
    let a = parts.next().unwrap_or("").to_string();
    let b = parts.next().unwrap_or("").to_string();
    (a, b)
}

#[test]
fn enter_updates_slot_b_title_price_and_change_without_stale_leak() {
    let mut app = loaded_app_with_quotes(&[
        ("SPY", "500.00", "+0.50%"),
        ("BBB", "222.22", "-2.22%"),
        ("CCC", "333.33", "+3.33%"),
    ]);
    app.chart_view.set_security_for(ChartSlot::A, sec("SPY"));
    app.chart_view.set_security_for(ChartSlot::B, sec("BBB"));

    let before = draw(&app, 120, 30);
    let (a_before, b_before) = slot_segments(&before);
    assert!(b_before.contains("US.BBB"), "old Slot B title present");
    assert!(b_before.contains("222.22") && b_before.contains("-2.22%"));

    // Select CCC row and press Enter.
    app.watchlist_context.move_active_to(2, 3);
    app.apply(Action::Enter);

    let after = draw(&app, 120, 30);
    let (a_after, b_after) = slot_segments(&after);
    assert!(b_after.contains("US.CCC"), "Slot B title shows new symbol");
    assert!(!b_after.contains("US.BBB"), "old Slot B symbol cannot leak");
    assert!(
        !b_after.contains("222.22") && !b_after.contains("-2.22%"),
        "old CHDR price/change gone"
    );
    assert!(
        b_after.contains("333.33") && b_after.contains("+3.33%"),
        "new quote shown when available"
    );
    // Slot A title remains unchanged (test 24).
    assert_eq!(a_after, a_before, "Slot A title untouched");

    // Subsequent live quote updates continue updating the Slot B title.
    if let ScreenState::Loaded { model, .. } = &mut app.state {
        for row in model.rows.iter_mut() {
            if row.security == sec("CCC") {
                row.last = "340.00".into();
                row.change_rate = "+4.00%".into();
            }
        }
    }
    let updated = draw(&app, 120, 30);
    let (_, b_updated) = slot_segments(&updated);
    assert!(b_updated.contains("US.CCC"));
    assert!(b_updated.contains("340.00") && b_updated.contains("+4.00%"));
}
