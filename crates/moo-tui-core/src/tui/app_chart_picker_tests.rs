//! P234 — Chart symbol picker and focus integration tests.

use super::*;
use crate::tui::chart_view::ChartSlot;
use crate::tui::input::{map_key_event, map_key_event_with_benchmark_picker, Action};
use crate::tui::ipc::TuiIpcClient;
use crate::tui::model::ChartSymbolPickerState;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn app() -> App {
    App::new(TuiIpcClient::new("/tmp/p234-test.sock"))
}

// ──────────────────────────────────────────────
// 1. Tab includes ChartArea in focus cycle
// ──────────────────────────────────────────────

#[test]
fn tab_reaches_chart_area_in_focus_cycle() {
    let mut app = app();
    assert_eq!(app.main_panel_focus, MainPanelFocus::Watchlist);
    app.apply(Action::TogglePanelFocus);
    assert_eq!(app.main_panel_focus, MainPanelFocus::ChartArea);
}

#[test]
fn tab_continues_past_chart_area() {
    let mut app = app();
    app.apply(Action::TogglePanelFocus); // Watchlist → ChartArea
    assert_eq!(app.main_panel_focus, MainPanelFocus::ChartArea);
    app.apply(Action::TogglePanelFocus); // ChartArea → next (Watchlist if no ETF/detail)
    assert_ne!(app.main_panel_focus, MainPanelFocus::ChartArea);
}

// ──────────────────────────────────────────────
// 2. Chart focus selects Slot A/B deterministically
// ──────────────────────────────────────────────

#[test]
fn entering_chart_focus_preserves_active_slot() {
    let mut app = app();
    assert_eq!(app.chart_view.active(), ChartSlot::A);
    app.apply(Action::TogglePanelFocus); // → ChartArea
    assert_eq!(app.chart_view.active(), ChartSlot::A);
}

// ──────────────────────────────────────────────
// 3. Left/Right switches Slot A ↔ B in chart focus
// ──────────────────────────────────────────────

#[test]
fn left_right_switches_slot_in_chart_focus() {
    let mut app = app();
    app.main_panel_focus = MainPanelFocus::ChartArea;
    assert_eq!(app.chart_view.active(), ChartSlot::A);
    app.apply(Action::MoveRight);
    assert_eq!(app.chart_view.active(), ChartSlot::B);
    app.apply(Action::MoveLeft);
    assert_eq!(app.chart_view.active(), ChartSlot::A);
}

#[test]
fn left_right_does_not_switch_slot_outside_chart_focus() {
    let mut app = app();
    assert_eq!(app.main_panel_focus, MainPanelFocus::Watchlist);
    assert_eq!(app.chart_view.active(), ChartSlot::A);
    app.apply(Action::MoveRight);
    assert_eq!(app.chart_view.active(), ChartSlot::A);
}

// ──────────────────────────────────────────────
// 4. Enter on A/B opens picker with correct target_slot
// ──────────────────────────────────────────────

#[test]
fn enter_on_slot_a_opens_picker_with_target_a() {
    let mut app = app();
    app.main_panel_focus = MainPanelFocus::ChartArea;
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    assert_eq!(app.chart_view.active(), ChartSlot::A);
    app.apply(Action::Enter);
    assert!(app.chart_symbol_picker_open());
    assert_eq!(app.chart_symbol_picker().unwrap().target_slot, ChartSlot::A);
}

#[test]
fn enter_on_slot_b_opens_picker_with_target_b() {
    let mut app = app();
    app.main_panel_focus = MainPanelFocus::ChartArea;
    app.chart_view.switch_active(); // now B
    app.apply(Action::Enter);
    assert!(app.chart_symbol_picker_open());
    assert_eq!(app.chart_symbol_picker().unwrap().target_slot, ChartSlot::B);
}

// ──────────────────────────────────────────────
// 5. Both slots use the same picker/action path
// ──────────────────────────────────────────────

#[test]
fn a_and_b_use_same_picker_struct() {
    // Structural proof: both use ChartSymbolPickerState
    let picker_a = ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]);
    let picker_b = ChartSymbolPickerState::new(ChartSlot::B, &[sec("AAPL")]);
    assert_eq!(picker_a.items.len(), picker_b.items.len());
    assert_eq!(picker_a.target_slot, ChartSlot::A);
    assert_eq!(picker_b.target_slot, ChartSlot::B);
}

// ──────────────────────────────────────────────
// 6. Picker reads current watchlist symbols
// ──────────────────────────────────────────────

#[test]
fn picker_items_come_from_securities() {
    let secs = vec![sec("AAPL"), sec("NVDA"), sec("TSLA")];
    let picker = ChartSymbolPickerState::new(ChartSlot::A, &secs);
    assert_eq!(picker.items.len(), 3);
    assert_eq!(picker.items[0].security, sec("AAPL"));
    assert_eq!(picker.items[2].security, sec("TSLA"));
}

// ──────────────────────────────────────────────
// 7. Up/Down navigation
// ──────────────────────────────────────────────

#[test]
fn picker_up_down_navigation() {
    let mut picker = ChartSymbolPickerState::new(ChartSlot::A, &[sec("A"), sec("B"), sec("C")]);
    assert_eq!(picker.selected_index, 0);
    picker.move_down();
    assert_eq!(picker.selected_index, 1);
    picker.move_down();
    assert_eq!(picker.selected_index, 2);
    picker.move_down(); // at end
    assert_eq!(picker.selected_index, 2);
    picker.move_up();
    assert_eq!(picker.selected_index, 1);
    picker.move_up();
    assert_eq!(picker.selected_index, 0);
    picker.move_up(); // at start
    assert_eq!(picker.selected_index, 0);
}

// ──────────────────────────────────────────────
// 8. Empty watchlist behavior
// ──────────────────────────────────────────────

#[test]
fn picker_empty_watchlist_is_safe() {
    let mut picker = ChartSymbolPickerState::new(ChartSlot::A, &[]);
    assert!(picker.items.is_empty());
    assert!(picker.selected_security().is_none());
    picker.move_up();
    picker.move_down();
    assert_eq!(picker.selected_index, 0);
}

// ──────────────────────────────────────────────
// 9. Esc cancels without mutation
// ──────────────────────────────────────────────

#[test]
fn esc_cancels_picker_without_mutation() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.main_panel_focus = MainPanelFocus::ChartArea;
    app.apply(Action::Enter); // open picker
    assert!(app.chart_symbol_picker_open());
    app.apply(Action::PickerCancel); // Esc
    assert!(!app.chart_symbol_picker_open());
    assert_eq!(
        app.chart_view.security(ChartSlot::A),
        Some(&sec("AAPL")),
        "slot unchanged after cancel"
    );
}

// ──────────────────────────────────────────────
// 10-11. Confirm on A updates only A / Confirm on B updates only B
// ──────────────────────────────────────────────

#[test]
fn confirm_on_a_updates_only_a() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_view.set_security_for(ChartSlot::B, sec("MSFT"));
    // Open picker for A with one item
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("NVDA")]));
    app.apply(Action::PickerApply);
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("NVDA")));
    assert_eq!(
        app.chart_view.security(ChartSlot::B),
        Some(&sec("MSFT")),
        "B unchanged"
    );
}

#[test]
fn confirm_on_b_updates_only_b() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_view.set_security_for(ChartSlot::B, sec("MSFT"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("TSLA")]));
    app.apply(Action::PickerApply);
    assert_eq!(
        app.chart_view.security(ChartSlot::A),
        Some(&sec("AAPL")),
        "A unchanged"
    );
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("TSLA")));
}

// ──────────────────────────────────────────────
// 12. Reassign same symbol is idempotent
// ──────────────────────────────────────────────

#[test]
fn reassign_same_symbol_is_idempotent() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
}

// ──────────────────────────────────────────────
// 13. A and B may select the same symbol
// ──────────────────────────────────────────────

#[test]
fn a_and_b_can_hold_same_symbol() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("AAPL")));
}

// ──────────────────────────────────────────────
// 14. Changing A does not mutate B (and vice versa)
// ──────────────────────────────────────────────

#[test]
fn changing_a_preserves_b() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_view.set_security_for(ChartSlot::B, sec("MSFT"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("NVDA")]));
    app.apply(Action::PickerApply);
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("NVDA")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("MSFT")));
}

#[test]
fn changing_b_preserves_a() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_view.set_security_for(ChartSlot::B, sec("MSFT"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("GOOG")]));
    app.apply(Action::PickerApply);
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("GOOG")));
}

// ──────────────────────────────────────────────
// 15. Watchlist mutation cannot create invalid picker index
// ──────────────────────────────────────────────

#[test]
fn clamp_to_items_prevents_out_of_bounds() {
    let mut picker = ChartSymbolPickerState::new(ChartSlot::A, &[sec("A"), sec("B"), sec("C")]);
    picker.selected_index = 2;
    // Simulate watchlist shrink
    picker.items.truncate(1);
    picker.clamp_to_items();
    assert_eq!(picker.selected_index, 0);
}

#[test]
fn clamp_to_empty_items_resets_to_zero() {
    let mut picker = ChartSymbolPickerState::new(ChartSlot::A, &[sec("A")]);
    picker.items.clear();
    picker.clamp_to_items();
    assert_eq!(picker.selected_index, 0);
    assert!(picker.selected_security().is_none());
}

// ──────────────────────────────────────────────
// 16. Modal consumes keys instead of background chart focus
// ──────────────────────────────────────────────

#[test]
fn chart_symbol_picker_consumes_modal_keys() {
    // When chart symbol picker is open, Up/Down/Enter/Esc are consumed.
    assert_eq!(
        map_key_event_with_benchmark_picker(press(KeyCode::Up), false, false, true, false, false),
        Some(Action::MoveUp)
    );
    assert_eq!(
        map_key_event_with_benchmark_picker(press(KeyCode::Down), false, false, true, false, false),
        Some(Action::MoveDown)
    );
    assert_eq!(
        map_key_event_with_benchmark_picker(
            press(KeyCode::Enter),
            false,
            false,
            true,
            false,
            false
        ),
        Some(Action::PickerApply)
    );
    assert_eq!(
        map_key_event_with_benchmark_picker(press(KeyCode::Esc), false, false, true, false, false),
        Some(Action::PickerCancel)
    );
    // Other keys are consumed (return None)
    assert_eq!(
        map_key_event_with_benchmark_picker(press(KeyCode::Tab), false, false, true, false, false),
        None
    );
    assert_eq!(
        map_key_event_with_benchmark_picker(press(KeyCode::Left), false, false, true, false, false),
        None
    );
}

// ──────────────────────────────────────────────
// 17. Tab maps to TogglePanelFocus (unchanged)
// ──────────────────────────────────────────────

#[test]
fn tab_maps_to_toggle_panel_focus() {
    assert_eq!(
        map_key_event(press(KeyCode::Tab), false, false, false),
        Some(Action::TogglePanelFocus)
    );
}

// ──────────────────────────────────────────────
// 18. Confirm on empty picker is no-op
// ──────────────────────────────────────────────

#[test]
fn confirm_on_empty_picker_is_noop() {
    let mut app = app();
    app.chart_view.set_security_for(ChartSlot::A, sec("AAPL"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[]));
    app.apply(Action::PickerApply);
    assert_eq!(
        app.chart_view.security(ChartSlot::A),
        Some(&sec("AAPL")),
        "empty picker confirm must not clear slot"
    );
    assert!(!app.chart_symbol_picker_open());
}

// ══════════════════════════════════════════════
// P236 — Candle universe reconciliation tests
// ══════════════════════════════════════════════

// ── 19. Cold symbol enters candle universe after picker confirm ──

#[test]
fn p236_cold_symbol_enters_candle_universe_after_picker_confirm_a() {
    let mut app = app();
    // Initially candle universe is empty.
    assert!(app.candle_universe.symbols.is_empty());
    // Picker confirms NVDA into slot A.
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("NVDA")]));
    app.apply(Action::PickerApply);
    assert!(
        app.candle_universe.symbols.contains(&sec("NVDA")),
        "cold symbol must enter candle universe, got: {:?}",
        app.candle_universe.symbols
    );
}

#[test]
fn p236_cold_symbol_enters_candle_universe_after_picker_confirm_b() {
    let mut app = app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("GOOG")]));
    app.apply(Action::PickerApply);
    assert!(
        app.candle_universe.symbols.contains(&sec("GOOG")),
        "cold symbol B must enter candle universe"
    );
}

// ── 20. Both slots → candle universe contains both ──

#[test]
fn p236_both_slots_in_candle_universe() {
    let mut app = app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("MSFT")]));
    app.apply(Action::PickerApply);
    assert!(app.candle_universe.symbols.contains(&sec("AAPL")));
    assert!(app.candle_universe.symbols.contains(&sec("MSFT")));
}

// ── 21. Same symbol in both slots → deduplicated ──

#[test]
fn p236_same_symbol_both_slots_deduplicated() {
    let mut app = app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    let count = app
        .candle_universe
        .symbols
        .iter()
        .filter(|s| *s == &sec("AAPL"))
        .count();
    assert_eq!(count, 1, "same symbol must be deduplicated");
}

// ── 22. Reassign same symbol → no generation bump ──

#[test]
fn p236_reassign_same_symbol_idempotent_generation() {
    let mut app = app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    let gen_after_first = app.candle_universe.generation;
    // Reassign same symbol.
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    assert_eq!(
        app.candle_universe.generation, gen_after_first,
        "reassigning same symbol must not bump generation"
    );
}

// ── 23. Change slot removes old from universe (if not in other slot) ──

#[test]
fn p236_change_slot_removes_old_symbol() {
    let mut app = app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    assert!(app.candle_universe.symbols.contains(&sec("AAPL")));
    // Change A to NVDA.
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("NVDA")]));
    app.apply(Action::PickerApply);
    assert!(
        app.candle_universe.symbols.contains(&sec("NVDA")),
        "new symbol must be in universe"
    );
    assert!(
        !app.candle_universe.symbols.contains(&sec("AAPL")),
        "old symbol must be removed (no other slot uses it)"
    );
}

// ── 24. Both slots same, remove one → still in universe ──

#[test]
fn p236_shared_symbol_survives_one_slot_change() {
    let mut app = app();
    // Both A and B = AAPL.
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    // Change B to MSFT.
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("MSFT")]));
    app.apply(Action::PickerApply);
    assert!(
        app.candle_universe.symbols.contains(&sec("AAPL")),
        "AAPL must survive because A still uses it"
    );
    assert!(app.candle_universe.symbols.contains(&sec("MSFT")));
}

// ── 25. Picker confirm uses same lifecycle as AssignChartSymbol ──

#[test]
fn p236_picker_and_assign_use_same_reconcile_path() {
    // Both paths should produce the same candle universe state.
    let mut app_picker = app();
    app_picker.chart_symbol_picker =
        Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("NVDA")]));
    app_picker.apply(Action::PickerApply);

    let mut app_assign = app();
    // Simulate AssignChartSymbol: need a visible row with NVDA.
    // We can just directly set the binding and reconcile.
    app_assign
        .chart_view
        .set_security_for(ChartSlot::A, sec("NVDA"));
    app_assign.reconcile_candle_universe();

    assert_eq!(
        app_picker.candle_universe.symbols, app_assign.candle_universe.symbols,
        "picker and assign must produce identical candle universe"
    );
}

// ── 26. Cache identity: OLD candle data keyed differently from NEW ──

#[test]
fn p236_cache_identity_old_vs_new() {
    // After slot change, candle_universe.accepts() rejects old generation.
    let mut app = app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("AAPL")]));
    app.apply(Action::PickerApply);
    let gen_old = app.candle_universe.generation;
    assert!(app.candle_universe.accepts(&sec("AAPL"), gen_old));

    // Change A to NVDA.
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("NVDA")]));
    app.apply(Action::PickerApply);
    let gen_new = app.candle_universe.generation;
    assert_ne!(gen_old, gen_new, "generation must advance");
    assert!(
        !app.candle_universe.accepts(&sec("AAPL"), gen_old),
        "old symbol under old generation must be rejected"
    );
    assert!(
        app.candle_universe.accepts(&sec("NVDA"), gen_new),
        "new symbol under new generation must be accepted"
    );
}

// ══════════════════════════════════════════════
// P237 — unified full-watchlist candle universe lifecycle
// ══════════════════════════════════════════════

use crate::tui::watchlist_membership::{build_snapshot, WatchlistMembershipState};
use moo::WatchlistGroupName;
use std::time::Instant;

/// Install an authoritative membership snapshot and run the production
/// cold-start/membership replacement path.
fn load_membership(app: &mut App, names: &[&str]) {
    let ordered: Vec<moo::Security> = names.iter().map(|s| sec(s)).collect();
    let snapshot = build_snapshot(
        1,
        WatchlistGroupName::new("P237Test").unwrap(),
        ordered,
        Instant::now(),
        1,
        1,
    )
    .unwrap();
    app.membership = WatchlistMembershipState::Ready(snapshot.clone());
    app.replace_watchlist_from_membership(&snapshot);
}

fn universe_has(app: &App, names: &[&str]) -> bool {
    names
        .iter()
        .all(|s| app.candle_universe.symbols.contains(&sec(s)))
}

// ── Full watchlist coverage ──

#[test]
fn p237_membership_with_1_symbol_places_all_in_universe() {
    let mut app = app();
    load_membership(&mut app, &["AAA"]);
    assert_eq!(app.candle_universe.symbols, vec![sec("AAA")]);
}

#[test]
fn p237_membership_with_4_symbols_places_all_four() {
    let mut app = app();
    load_membership(&mut app, &["A", "B", "C", "D"]);
    assert!(universe_has(&app, &["A", "B", "C", "D"]));
    assert_eq!(app.candle_universe.symbols.len(), 4);
}

#[test]
fn p237_membership_with_5_symbols_has_no_first_four_limit() {
    let mut app = app();
    load_membership(&mut app, &["A", "B", "C", "D", "E"]);
    assert_eq!(
        app.candle_universe.symbols,
        vec![sec("A"), sec("B"), sec("C"), sec("D"), sec("E")],
        "symbol #5 must be in the candle universe (no take(4))"
    );
}

#[test]
fn p237_membership_with_12_symbols_covers_every_symbol() {
    let mut app = app();
    let names: Vec<String> = (0..12).map(|i| format!("S{i:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    load_membership(&mut app, &refs);
    assert_eq!(app.candle_universe.symbols.len(), 12);
    for name in &names {
        let security = moo::Security::new(moo::Market::Us, name.as_str());
        assert!(app.candle_universe.symbols.contains(&security));
    }
}

// ── Watchlist mutation ──

#[test]
fn p237_adding_watchlist_symbols_adds_all_new_symbols() {
    let mut app = app();
    load_membership(&mut app, &["A", "B", "C"]);
    let generation_before = app.candle_universe.generation;
    load_membership(&mut app, &["A", "B", "C", "D", "E"]);
    assert!(universe_has(&app, &["A", "B", "C", "D", "E"]));
    assert!(
        app.candle_universe.generation > generation_before,
        "membership growth must advance generation"
    );
}

#[test]
fn p237_removing_watchlist_symbols_removes_unused() {
    let mut app = app();
    load_membership(&mut app, &["A", "B", "C", "D"]);
    load_membership(&mut app, &["A", "C"]);
    assert_eq!(app.candle_universe.symbols, vec![sec("A"), sec("C")]);
}

#[test]
fn p237_chart_bound_extra_survives_watchlist_removal_union_policy() {
    let mut app = app();
    load_membership(&mut app, &["A", "B"]);
    // Bind slot A to X, which is outside the current watchlist.
    app.chart_view.set_security_for(ChartSlot::A, sec("X"));
    app.reconcile_candle_universe();
    // Watchlist shrinks to just A.
    load_membership(&mut app, &["A"]);
    assert!(
        app.candle_universe.symbols.contains(&sec("X")),
        "chart-bound symbol outside the watchlist must be preserved (union policy)"
    );
    assert!(app.candle_universe.symbols.contains(&sec("A")));
}

// ── Chart assignment must not shrink the full-watchlist universe ──

#[test]
fn p237_slot_assignment_keeps_full_watchlist_universe() {
    let mut app = app();
    load_membership(&mut app, &["A", "B", "C", "D", "E"]);
    assert_eq!(app.candle_universe.symbols.len(), 5);
    let generation_before = app.candle_universe.generation;
    // Change slot A from its default binding to E (already in watchlist).
    app.chart_view.set_security_for(ChartSlot::A, sec("E"));
    app.reconcile_candle_universe();
    assert!(
        universe_has(&app, &["A", "B", "C", "D", "E"]),
        "chart assignment must NOT shrink universe to slot bindings only, got: {:?}",
        app.candle_universe.symbols
    );
    assert_eq!(
        app.candle_universe.generation, generation_before,
        "desired set unchanged → no generation bump"
    );
}

#[test]
fn p237_picker_confirm_on_late_watchlist_symbol_preserves_universe() {
    let mut app = app();
    load_membership(&mut app, &["S01", "S02", "S03", "S04", "S05"]);
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(
        ChartSlot::A,
        &[sec("S01"), sec("S02"), sec("S03"), sec("S04"), sec("S05")],
    ));
    if let Some(picker) = app.chart_symbol_picker.as_mut() {
        picker.move_down();
        picker.move_down();
        picker.move_down();
        picker.move_down(); // select S05
    }
    app.apply(Action::PickerApply);
    assert!(app.candle_universe.symbols.contains(&sec("S05")));
    assert_eq!(
        app.candle_universe.symbols.len(),
        5,
        "picker confirm must preserve full watchlist coverage"
    );
}

// ── Shared-symbol semantics under full-watchlist coverage ──

#[test]
fn p237_shared_symbol_survives_when_both_slots_move_away() {
    let mut app = app();
    load_membership(&mut app, &["XYZ", "AAA", "BBB"]);
    // Both slots bound to XYZ (a watchlist member).
    app.chart_view.set_security_for(ChartSlot::A, sec("XYZ"));
    app.chart_view.set_security_for(ChartSlot::B, sec("XYZ"));
    app.reconcile_candle_universe();
    // Move both slots away from XYZ.
    app.chart_view.set_security_for(ChartSlot::A, sec("AAA"));
    app.chart_view.set_security_for(ChartSlot::B, sec("BBB"));
    app.reconcile_candle_universe();
    assert!(
        app.candle_universe.symbols.contains(&sec("XYZ")),
        "watchlist member XYZ must survive even when no slot references it"
    );
}

// ── Idempotence / dedup / generation ──

#[test]
fn p237_reconcile_same_desired_set_is_idempotent() {
    let mut app = app();
    load_membership(&mut app, &["A", "B", "C"]);
    let generation = app.candle_universe.generation;
    app.reconcile_candle_universe();
    app.reconcile_candle_universe();
    assert_eq!(app.candle_universe.generation, generation);
}

#[test]
fn p237_duplicate_watchlist_and_slot_demand_is_deduplicated() {
    let mut app = app();
    load_membership(&mut app, &["A", "B"]);
    app.chart_view.set_security_for(ChartSlot::A, sec("A"));
    app.chart_view.set_security_for(ChartSlot::B, sec("A"));
    app.reconcile_candle_universe();
    let count = app
        .candle_universe
        .symbols
        .iter()
        .filter(|s| **s == sec("A"))
        .count();
    assert_eq!(count, 1, "duplicate demand must produce one entry");
}

#[test]
fn p237_membership_reorder_only_does_not_churn_membership_driven_generation_twice() {
    let mut app = app();
    load_membership(&mut app, &["A", "B", "C"]);
    let generation = app.candle_universe.generation;
    // Same set, different order: transition records order change only.
    load_membership(&mut app, &["C", "A", "B"]);
    assert!(
        app.candle_universe.generation > generation,
        "order is identity for CandleChartUniverse::transition; document observed behavior"
    );
    let after_reorder = app.candle_universe.generation;
    // Repeating identical order is idempotent.
    load_membership(&mut app, &["C", "A", "B"]);
    assert_eq!(app.candle_universe.generation, after_reorder);
}
