use super::*;
use crate::tui::chart_view::ChartSlot;
use crate::tui::model::ChartSymbolPickerState;
use ratatui::{backend::TestBackend, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn app_with_picker(slot: ChartSlot, securities: &[moo::Security]) -> App {
    let mut app = App::new(crate::tui::ipc::TuiIpcClient::new("/tmp/p235-test.sock"));
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(slot, securities));
    app
}

fn render_to_buffer(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| {
            render(frame, app, frame.area());
        })
        .unwrap();
    terminal.backend().buffer().clone()
}

fn buffer_text(buf: &ratatui::buffer::Buffer) -> String {
    let mut text = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            text.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
        }
        text.push('\n');
    }
    text
}

// ── 1. Not rendered when None ──────────────────────────────

#[test]
fn not_rendered_when_none() {
    let app = App::new(crate::tui::ipc::TuiIpcClient::new("/tmp/p235-test.sock"));
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(!text.contains("Load Symbol"), "popup should not appear");
}

// ── 2. Rendered when open ──────────────────────────────────

#[test]
fn rendered_when_open() {
    let app = app_with_picker(ChartSlot::A, &[sec("AAPL"), sec("NVDA")]);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(text.contains("Load Symbol"), "popup should appear");
}

// ── 3. Slot A title ────────────────────────────────────────

#[test]
fn slot_a_title_correct() {
    let app = app_with_picker(ChartSlot::A, &[sec("AAPL")]);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("Slot A"),
        "title must say Slot A, got:\n{text}"
    );
}

// ── 4. Slot B title ────────────────────────────────────────

#[test]
fn slot_b_title_correct() {
    let app = app_with_picker(ChartSlot::B, &[sec("MSFT")]);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("Slot B"),
        "title must say Slot B, got:\n{text}"
    );
}

// ── 5. A and B identical structure ─────────────────────────

#[test]
fn a_and_b_identical_structure_except_label() {
    let secs = vec![sec("AAPL"), sec("NVDA")];
    let text_a = buffer_text(&render_to_buffer(
        &app_with_picker(ChartSlot::A, &secs),
        50,
        15,
    ));
    let text_b = buffer_text(&render_to_buffer(
        &app_with_picker(ChartSlot::B, &secs),
        50,
        15,
    ));
    // Replace "Slot A" / "Slot B" to compare structure.
    let norm_a = text_a.replace("Slot A", "Slot X");
    let norm_b = text_b.replace("Slot B", "Slot X");
    assert_eq!(norm_a, norm_b, "A and B must be structurally identical");
}

// ── 6. Selected row gets highlight marker ──────────────────

#[test]
fn selected_row_has_marker() {
    let app = app_with_picker(ChartSlot::A, &[sec("AAPL"), sec("NVDA")]);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("> US.AAPL"),
        "first item should be selected with '>' marker, got:\n{text}"
    );
}

// ── 7. Changing selected_index changes highlighted row ─────

#[test]
fn changing_selected_index_changes_highlight() {
    let mut app = app_with_picker(ChartSlot::A, &[sec("AAPL"), sec("NVDA")]);
    app.chart_symbol_picker.as_mut().unwrap().selected_index = 1;
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("> US.NVDA"),
        "second item should be selected, got:\n{text}"
    );
    assert!(
        !text.contains("> US.AAPL"),
        "first item should not have marker, got:\n{text}"
    );
}

// ── 8. Empty picker shows empty state ──────────────────────

#[test]
fn empty_picker_shows_empty_state() {
    let app = app_with_picker(ChartSlot::A, &[]);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("No symbols"),
        "empty state message expected, got:\n{text}"
    );
}

// ── 9. Long list keeps selected visible ────────────────────

#[test]
fn long_list_viewport_keeps_selected_visible() {
    let secs: Vec<moo::Security> = (0..30).map(|i| sec(&format!("SYM{i:02}"))).collect();
    let mut app = app_with_picker(ChartSlot::A, &secs);
    // Select the last item.
    app.chart_symbol_picker.as_mut().unwrap().selected_index = 29;
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("US.SYM29"),
        "last item must be visible, got:\n{text}"
    );
}

// ── 10. First item visible when selected ───────────────────

#[test]
fn first_item_visible_when_selected() {
    let secs: Vec<moo::Security> = (0..30).map(|i| sec(&format!("SYM{i:02}"))).collect();
    let app = app_with_picker(ChartSlot::A, &secs);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("US.SYM00"),
        "first item must be visible, got:\n{text}"
    );
}

// ── 11. Last item becomes visible when selected ────────────

#[test]
fn last_item_becomes_visible_when_selected() {
    let secs: Vec<moo::Security> = (0..30).map(|i| sec(&format!("SYM{i:02}"))).collect();
    let mut app = app_with_picker(ChartSlot::A, &secs);
    app.chart_symbol_picker.as_mut().unwrap().selected_index = 29;
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        text.contains("> US.SYM29"),
        "last item must be highlighted, got:\n{text}"
    );
}

// ── 12. Small terminal does not panic ──────────────────────

#[test]
fn small_terminal_does_not_panic() {
    let app = app_with_picker(ChartSlot::A, &[sec("AAPL")]);
    // Very small terminals: 10×5, 4×3, 1×1
    let _ = render_to_buffer(&app, 10, 5);
    let _ = render_to_buffer(&app, 4, 3);
    let _ = render_to_buffer(&app, 1, 1);
}

// ── 13. Confirm closes popup (subsequent render) ───────────

#[test]
fn confirm_closes_popup_on_subsequent_render() {
    use crate::tui::input::Action;
    let mut app = app_with_picker(ChartSlot::A, &[sec("AAPL")]);
    app.apply(Action::PickerApply);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        !text.contains("Load Symbol"),
        "popup must not appear after confirm"
    );
}

// ── 14. Cancel closes popup (subsequent render) ────────────

#[test]
fn cancel_closes_popup_on_subsequent_render() {
    use crate::tui::input::Action;
    let mut app = app_with_picker(ChartSlot::A, &[sec("AAPL")]);
    app.apply(Action::PickerCancel);
    let buf = render_to_buffer(&app, 50, 15);
    let text = buffer_text(&buf);
    assert!(
        !text.contains("Load Symbol"),
        "popup must not appear after cancel"
    );
}

// ── 15. Focus indicator correct after close ────────────────

#[test]
fn focus_indicator_consistent_after_close() {
    use crate::tui::input::Action;
    use crate::tui::model::MainPanelFocus;

    let mut app = App::new(crate::tui::ipc::TuiIpcClient::new("/tmp/p235-test.sock"));
    // First set focus to ChartArea.
    app.apply(Action::TogglePanelFocus); // Watchlist → ChartArea
    assert_eq!(app.main_panel_focus(), MainPanelFocus::ChartArea);
    app.chart_view.switch_active(); // B
                                    // Now open the picker.
    app.chart_symbol_picker = Some(ChartSymbolPickerState::new(ChartSlot::B, &[sec("AAPL")]));
    app.apply(Action::PickerCancel);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::ChartArea);
    assert_eq!(app.chart_view.active(), ChartSlot::B);
}
