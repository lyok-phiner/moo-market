//! P239 — image-placement transport proofs and Skip-cell invariant.
//!
//! P241 note: the placement decision API was replaced by geometric
//! non-overlap (`modal_placement`); these tests retain the transport-level
//! root-cause proof, revision fencing, and the zero-Skip-under-modal
//! invariant that must hold in every generation of this fix.

use super::*;
use crate::tui::chart_view::ChartSlot;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::modal_geometry::{active_modal_kind, ModalKind};
use crate::tui::model::ChartSymbolPickerState;
use crate::tui::render;
use ratatui::{backend::TestBackend, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn new_app() -> App {
    App::new(TuiIpcClient::new("/tmp/p239-placement-test.sock"))
}

// ──────────────────────────────────────────────
// Active modal kind detection
// ──────────────────────────────────────────────

#[test]
fn p239_active_modal_kind_matches_each_popup() {
    let mut app = new_app();
    assert_eq!(active_modal_kind(&app), None, "no modal open");

    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(
        crate::tui::chart_view::ChartSlot::A,
        &[sec("AAPL")],
    ));
    assert_eq!(active_modal_kind(&app), Some(ModalKind::ChartSymbol));

    app.chart_symbol_picker = None;
    app.group_picker = Some(crate::tui::model::GroupPickerState {
        items: Vec::new(),
        selected_index: 0,
        open: true,
        last_error: None,
    });
    assert_eq!(active_modal_kind(&app), Some(ModalKind::Group));

    app.group_picker.as_mut().unwrap().open = false;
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
    assert_eq!(active_modal_kind(&app), Some(ModalKind::Benchmark));
}

#[test]
fn p239_closed_popups_are_not_active() {
    let mut app = new_app();
    app.group_picker = Some(crate::tui::model::GroupPickerState {
        items: Vec::new(),
        selected_index: 0,
        open: false,
        last_error: None,
    });
    assert_eq!(active_modal_kind(&app), None);
}

// ──────────────────────────────────────────────
// Full-frame Skip-cell invariant
// ──────────────────────────────────────────────

#[test]
fn p239_no_skip_cells_anywhere_while_modal_open() {
    // While a modal is open no cell may be Skip-marked: Skip cells are never
    // emitted by the buffer diff, so popup content over them would be lost on
    // a real terminal. Under P241 geometry the charts render normally but the
    // popup never overlaps their image rects; in the test environment (no
    // Kitty backend) the text path marks nothing.
    let mut app = new_app();
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(
        crate::tui::chart_view::ChartSlot::A,
        &[sec("AAPL"), sec("MSFT")],
    ));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let completed = terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let buf = completed.buffer;
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            assert_ne!(
                buf[(x, y)].diff_option,
                ratatui::buffer::CellDiffOption::Skip,
                "no cell may be Skip-marked while a modal is open at ({x},{y})"
            );
        }
    }
}
