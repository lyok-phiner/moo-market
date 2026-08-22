use crate::tui::app::App;
use crate::tui::{
    components::popup_block,
    theme::{SelectionRole, SurfaceRole, TextRole},
};
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Clear, Paragraph, Wrap},
    Frame,
};

/// P235 — Render the chart symbol picker overlay when open.
///
/// This function mirrors the benchmark picker rendering pattern:
///   1. derive centered popup area;
///   2. clear overlay;
///   3. render bordered block with slot-aware title;
///   4. render symbol list with selected-row highlight;
///   5. show empty state when no items.
///
/// Consumes authoritative state from `ChartSymbolPickerState` — no
/// mutable selection state in the renderer.
pub(crate) fn render(frame: &mut Frame<'_>, app: &App, modal: Rect) {
    let Some(picker) = app.chart_symbol_picker() else {
        return;
    };
    // 2 rows for border. Reserve 1 row for the instruction footer.
    let inner_height = modal.height.saturating_sub(2) as usize;
    let list_height = inner_height.saturating_sub(1).max(1);

    frame.render_widget(Clear, modal);

    let title = format!("Load Symbol — Slot {}", picker.target_slot.as_str());

    if picker.items.is_empty() {
        let lines = vec![
            Line::from(""),
            Line::from(Span::styled(
                "No symbols in current watchlist",
                app.theme().text_style(TextRole::Muted),
            )),
            Line::from(""),
            Line::from("Esc Close"),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .style(app.theme().surface_style(SurfaceRole::Popup))
                .wrap(Wrap { trim: true })
                .block(popup_block(app.theme(), title)),
            modal,
        );
        return;
    }

    // Viewport scrolling: keep selected_index visible.
    let page_size = list_height;
    let max_offset = picker.items.len().saturating_sub(page_size);
    let offset = picker
        .selected_index
        .saturating_sub(page_size.saturating_sub(1))
        .min(max_offset);
    let end = (offset + page_size).min(picker.items.len());

    let mut lines: Vec<Line<'_>> = Vec::with_capacity(page_size + 1);
    for (i, item) in picker.items[offset..end].iter().enumerate() {
        let absolute = offset + i;
        let style = if absolute == picker.selected_index {
            app.theme().selection_style(SelectionRole::AccentRow)
        } else {
            app.theme().text_style(TextRole::Primary)
        };
        let marker = if absolute == picker.selected_index {
            "> "
        } else {
            "  "
        };
        lines.push(Line::from(Span::styled(
            format!("{marker}{}", item.label),
            style,
        )));
    }
    lines.push(Line::from("↑/↓ Navigate  Enter Apply  Esc Cancel"));
    frame.render_widget(
        Paragraph::new(lines)
            .style(app.theme().surface_style(SurfaceRole::Popup))
            .wrap(Wrap { trim: true })
            .block(popup_block(app.theme(), title)),
        modal,
    );
}

#[cfg(test)]
mod tests {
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
}
