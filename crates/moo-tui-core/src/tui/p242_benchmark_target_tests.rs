//! P242 — benchmark picker targets the active chart slot.
//!
//! The symbol picker already captured `target_slot` at open time (P234); the
//! benchmark picker historically derived its subject from the watchlist
//! selection instead, so confirming with Slot B active changed Slot A's RS.
//! These tests lock the slot-captured pattern end to end.

use super::{app_test_fixtures::*, *};
use crate::tui::chart_view::ChartSlot;
use crate::tui::input::Action;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::model::ChartSymbolPickerState;
use moo_domain::{BenchmarkId, Symbol};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn new_app() -> App {
    App::new(TuiIpcClient::new("/tmp/p242-benchmark-test.sock"))
}

/// Loaded app with A=AAPL and B=MSFT (reconcile_chart_bindings runs inside
/// apply_load_result).
fn app_with_slots() -> App {
    let mut app = new_app();
    app.apply_load_result(Ok(load_result(&["AAPL", "MSFT"], None, true)), None);
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("MSFT")));
    app
}

/// The commit path starts an async symbol-rebind transaction; the synchronous
/// observable contract is the started transaction plus the published status
/// naming the captured subject.
fn committed_subject(app: &App) -> Option<String> {
    if !app.startup_worker_is_rs_only {
        return None;
    }
    match app.state() {
        ScreenState::Loaded {
            last_error: Some(text),
            ..
        } => text
            .split("RS benchmark for ")
            .nth(1)
            .map(|rest| rest.split_whitespace().next().unwrap_or("").to_string()),
        _ => None,
    }
}

fn first_non_default_candidate() -> BenchmarkId {
    BenchmarkId::candidates()
        .into_iter()
        .find(|id| id.as_str() != "US.QQQ")
        .expect("a non-default approved benchmark exists")
}

// ──────────────────────────────────────────────
// Target-slot capture at open time (§15.1/2/10)
// ──────────────────────────────────────────────

#[test]
fn p242_slot_a_opens_picker_with_target_a() {
    let mut app = app_with_slots();
    app.open_benchmark_picker();
    let picker = app.benchmark_picker.as_ref().expect("picker open");
    assert_eq!(picker.target_slot, ChartSlot::A);
    assert_eq!(picker.symbol, "US.AAPL", "subject is Slot A's bound symbol");
}

#[test]
fn p242_slot_b_opens_picker_with_target_b() {
    let mut app = app_with_slots();
    app.chart_view.switch_active(); // Slot B active
    app.open_benchmark_picker();
    let picker = app.benchmark_picker.as_ref().expect("picker open");
    assert_eq!(picker.target_slot, ChartSlot::B);
    assert_eq!(picker.symbol, "US.MSFT", "subject is Slot B's bound symbol");
}

#[test]
fn p242_picker_target_frozen_after_open() {
    // Even if the active slot changed after open (impossible via input while
    // the modal consumes keys, but locked at the state level), confirmation
    // must use the captured identity.
    let mut app = app_with_slots();
    app.chart_view.switch_active(); // B active
    app.open_benchmark_picker();
    app.chart_view.switch_active(); // back to A — must not affect the picker
    let picker = app.benchmark_picker.as_ref().expect("picker open");
    assert_eq!(picker.target_slot, ChartSlot::B);
    assert_eq!(picker.symbol, "US.MSFT");
}

// ──────────────────────────────────────────────
// Confirm applies only to the captured slot's symbol (§15.3–6)
// ──────────────────────────────────────────────

#[test]
fn p242_confirm_with_slot_b_active_updates_only_b_symbol_benchmark() {
    let mut app = app_with_slots();
    app.chart_view.switch_active(); // B active
    app.open_benchmark_picker();
    if let Some(picker) = app.benchmark_picker.as_mut() {
        let candidate = first_non_default_candidate();
        picker.selected_index = picker
            .items
            .iter()
            .position(|item| item.benchmark == candidate.as_str())
            .expect("candidate listed");
    }
    app.apply_benchmark_picker();

    // Transaction started for the CAPTURED Slot B subject only.
    assert_eq!(
        committed_subject(&app).as_deref(),
        Some("US.MSFT"),
        "confirm with B active must rebind B's symbol, not A's"
    );
    let msft = Symbol::parse_qualified("US.MSFT").unwrap();
    let aapl = Symbol::parse_qualified("US.AAPL").unwrap();
    assert_eq!(
        app.rs_policy.resolve_benchmark_for(&aapl).as_str(),
        app.rs_policy.default.as_str(),
        "Slot A symbol benchmark must remain the default"
    );
    assert!(!app.rs_policy.symbol_overrides.contains_key(&aapl));
    let _ = msft;
}

#[test]
fn p242_confirm_with_slot_a_active_does_not_mutate_b() {
    let mut app = app_with_slots();
    // Slot A active by default.
    app.open_benchmark_picker();
    if let Some(picker) = app.benchmark_picker.as_mut() {
        let candidate = first_non_default_candidate();
        picker.selected_index = picker
            .items
            .iter()
            .position(|item| item.benchmark == candidate.as_str())
            .expect("candidate listed");
    }
    app.apply_benchmark_picker();

    assert_eq!(
        committed_subject(&app).as_deref(),
        Some("US.AAPL"),
        "confirm with A active must rebind A's symbol"
    );
    let msft = Symbol::parse_qualified("US.MSFT").unwrap();
    assert_eq!(
        app.rs_policy.resolve_benchmark_for(&msft).as_str(),
        app.rs_policy.default.as_str(),
        "Slot B benchmark must remain untouched"
    );
    assert!(!app
        .rs_policy
        .symbol_overrides
        .contains_key(&Symbol::parse_qualified("US.MSFT").unwrap()));
}

// ──────────────────────────────────────────────
// Benchmark assignment must not mutate symbols (§8)
// ──────────────────────────────────────────────

#[test]
fn p242_benchmark_confirm_does_not_mutate_slot_symbols() {
    let mut app = app_with_slots();
    app.chart_view.switch_active(); // B active
    app.open_benchmark_picker();
    if let Some(picker) = app.benchmark_picker.as_mut() {
        let candidate = first_non_default_candidate();
        picker.selected_index = picker
            .items
            .iter()
            .position(|item| item.benchmark == candidate.as_str())
            .expect("candidate listed");
    }
    app.apply_benchmark_picker();

    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("MSFT")));
}

// ──────────────────────────────────────────────
// Esc cancels without mutation (§14/§15.11)
// ──────────────────────────────────────────────

#[test]
fn p242_esc_cancels_without_benchmark_mutation() {
    let mut app = app_with_slots();
    app.chart_view.switch_active(); // B active
    app.open_benchmark_picker();
    assert!(app.benchmark_picker_open());

    // Input routing: Esc maps to PickerCancel in the benchmark branch.
    assert!(!app.apply(Action::PickerCancel), "cancel must not quit");
    assert!(!app.benchmark_picker_open(), "picker closed");

    let msft = Symbol::parse_qualified("US.MSFT").unwrap();
    assert_eq!(
        app.rs_policy.resolve_benchmark_for(&msft).as_str(),
        app.rs_policy.default.as_str(),
        "Esc must not mutate any benchmark"
    );
}

// ──────────────────────────────────────────────
// Shared / idempotent benchmarks (§9/§10)
// ──────────────────────────────────────────────

#[test]
fn p242_same_benchmark_reassignment_is_idempotent() {
    let mut app = app_with_slots();
    // Slot A subject AAPL currently resolves to the default; choosing
    // "Use default" takes the no-op path and must not create an override.
    app.open_benchmark_picker();
    if let Some(picker) = app.benchmark_picker.as_mut() {
        picker.selected_index = 0; // "Use default (...)"
    }
    app.apply_benchmark_picker();

    let aapl = Symbol::parse_qualified("US.AAPL").unwrap();
    assert!(!app.rs_policy.symbol_overrides.contains_key(&aapl));
    assert_eq!(
        app.rs_policy.resolve_benchmark_for(&aapl).as_str(),
        app.rs_policy.default.as_str()
    );
}

#[test]
fn p242_both_slots_sharing_a_symbol_change_together_by_identity() {
    // A and B bound to the same symbol: benchmark ownership is per-symbol,
    // so one override serves both slots (downstream data deduplication).
    let mut app = app_with_slots();
    app.chart_view.set_security_for(ChartSlot::B, sec("AAPL"));
    app.chart_view.switch_active(); // B active
    app.open_benchmark_picker();
    if let Some(picker) = app.benchmark_picker.as_mut() {
        let candidate = first_non_default_candidate();
        picker.selected_index = picker
            .items
            .iter()
            .position(|item| item.benchmark == candidate.as_str())
            .expect("candidate listed");
    }
    app.apply_benchmark_picker();

    assert_eq!(
        committed_subject(&app).as_deref(),
        Some("US.AAPL"),
        "shared-symbol confirm rebinds the single shared identity"
    );
    // Both slots still reference the shared symbol.
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("AAPL")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("AAPL")));
}

// ──────────────────────────────────────────────
// Working symbol-picker path regression (§7/§15.14)
// ──────────────────────────────────────────────

#[test]
fn p242_symbol_picker_still_targets_slot_b_only() {
    let mut app = app_with_slots();
    app.chart_view.switch_active(); // B active
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("NVDA")]));
    app.apply(Action::PickerApply);

    assert_eq!(
        app.chart_view.security(ChartSlot::B),
        Some(&sec("NVDA")),
        "Slot B symbol assignment must keep working"
    );
    assert_eq!(
        app.chart_view.security(ChartSlot::A),
        Some(&sec("AAPL")),
        "Slot A must remain untouched"
    );
}

#[test]
fn p242_symbol_picker_slot_a_unchanged() {
    let mut app = app_with_slots();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::A, &[sec("NVDA")]));
    app.apply(Action::PickerApply);
    assert_eq!(app.chart_view.security(ChartSlot::A), Some(&sec("NVDA")));
    assert_eq!(app.chart_view.security(ChartSlot::B), Some(&sec("MSFT")));
}
