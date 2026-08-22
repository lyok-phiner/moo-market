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

/// Render the group picker as a centered popup overlay.
///
/// Mirrors the benchmark-picker / chart-symbol-picker overlay pattern:
///   1. derive centered popup area;
///   2. clear overlay;
///   3. render bordered block with title;
///   4. render group list with selected-row highlight;
///   5. show error/empty state when applicable.
pub(crate) fn render(frame: &mut Frame<'_>, app: &App, modal: Rect) {
    let Some(picker) = app.picker_state() else {
        return;
    };
    if !picker.open {
        return;
    }
    // 2 rows for border. Reserve 1 row for instruction footer, 1 for error.
    let inner_height = modal.height.saturating_sub(2) as usize;
    let error_rows = if picker.last_error.is_some() { 1 } else { 0 };
    let footer_rows = 1;
    let list_height = inner_height
        .saturating_sub(error_rows)
        .saturating_sub(footer_rows)
        .max(1);

    frame.render_widget(Clear, modal);

    if picker.items.is_empty() {
        let mut lines = Vec::new();
        if let Some(err) = &picker.last_error {
            lines.push(Line::from(Span::styled(
                err.clone(),
                app.theme().text_style(TextRole::Muted),
            )));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "No groups available",
            app.theme().text_style(TextRole::Muted),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from("Esc Close"));
        frame.render_widget(
            Paragraph::new(lines)
                .style(app.theme().surface_style(SurfaceRole::Popup))
                .wrap(Wrap { trim: true })
                .block(popup_block(app.theme(), "Watchlist Group")),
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

    let mut lines: Vec<Line<'_>> = Vec::with_capacity(inner_height);
    if let Some(err) = &picker.last_error {
        lines.push(Line::from(Span::styled(
            err.clone(),
            app.theme().text_style(TextRole::Muted),
        )));
    }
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
            .block(popup_block(app.theme(), "Watchlist Group")),
        modal,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::ipc::TuiIpcClient;
    use crate::tui::model::{GroupPickerItem, GroupPickerState};
    use ratatui::{backend::TestBackend, Terminal};

    fn app_with_groups(groups: &[(&str, u32)]) -> App {
        let mut app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
        let items: Vec<GroupPickerItem> = groups
            .iter()
            .map(|(name, count)| GroupPickerItem {
                label: format!("{name} ({count})"),
                group_name: name.to_string(),
            })
            .collect();
        app.group_picker = Some(GroupPickerState {
            items,
            selected_index: 0,
            open: true,
            last_error: None,
        });
        app
    }

    fn render_to_text(app: &App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render(frame, app, frame.area());
            })
            .unwrap();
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

    #[test]
    fn not_rendered_when_no_picker() {
        let app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
        let text = render_to_text(&app, 50, 15);
        assert!(!text.contains("Watchlist Group"));
    }

    #[test]
    fn not_rendered_when_picker_closed() {
        let mut app = app_with_groups(&[("Tech", 5)]);
        app.group_picker.as_mut().unwrap().open = false;
        let text = render_to_text(&app, 50, 15);
        assert!(!text.contains("Watchlist Group"));
    }

    #[test]
    fn rendered_when_open() {
        let app = app_with_groups(&[("Tech", 5), ("Finance", 3)]);
        let text = render_to_text(&app, 50, 15);
        assert!(text.contains("Watchlist Group"), "title must appear");
        assert!(text.contains("Tech"), "first group must appear");
        assert!(text.contains("Finance"), "second group must appear");
    }

    #[test]
    fn selected_row_has_marker_and_highlight() {
        let app = app_with_groups(&[("Tech", 5), ("Finance", 3)]);
        let text = render_to_text(&app, 50, 15);
        assert!(
            text.contains("> Tech (5)"),
            "first group must be selected with marker, got:\n{text}"
        );
    }

    #[test]
    fn changing_selected_index_moves_marker() {
        let mut app = app_with_groups(&[("Tech", 5), ("Finance", 3)]);
        app.group_picker.as_mut().unwrap().selected_index = 1;
        let text = render_to_text(&app, 50, 15);
        assert!(
            text.contains("> Finance (3)"),
            "second group must be selected, got:\n{text}"
        );
        assert!(!text.contains("> Tech"), "first group must not have marker");
    }

    #[test]
    fn empty_groups_shows_empty_state() {
        let mut app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
        app.group_picker = Some(GroupPickerState {
            items: vec![],
            selected_index: 0,
            open: true,
            last_error: None,
        });
        let text = render_to_text(&app, 50, 15);
        assert!(
            text.contains("No groups"),
            "empty message expected, got:\n{text}"
        );
    }

    #[test]
    fn error_message_visible() {
        let mut app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
        app.group_picker = Some(GroupPickerState {
            items: vec![GroupPickerItem {
                label: "MyGroup (2)".into(),
                group_name: "MyGroup".into(),
            }],
            selected_index: 0,
            open: true,
            last_error: Some("metadata unavailable".into()),
        });
        let text = render_to_text(&app, 60, 15);
        assert!(
            text.contains("metadata unavailable"),
            "error must be visible, got:\n{text}"
        );
    }

    #[test]
    fn long_list_keeps_selected_visible() {
        let groups: Vec<(&str, u32)> = (0..30)
            .map(|i| {
                // Leak a string to get a &'static str for the tuple
                let s: &str = Box::leak(format!("Group{i:02}").into_boxed_str());
                (s, i)
            })
            .collect();
        let mut app = app_with_groups(&groups);
        app.group_picker.as_mut().unwrap().selected_index = 29;
        let text = render_to_text(&app, 50, 15);
        assert!(
            text.contains("Group29"),
            "last group must be visible, got:\n{text}"
        );
    }

    #[test]
    fn small_terminal_does_not_panic() {
        let app = app_with_groups(&[("Tech", 5)]);
        let _ = render_to_text(&app, 10, 5);
        let _ = render_to_text(&app, 4, 3);
        let _ = render_to_text(&app, 1, 1);
    }

    #[test]
    fn footer_instruction_visible() {
        let app = app_with_groups(&[("Tech", 5)]);
        let text = render_to_text(&app, 60, 15);
        assert!(
            text.contains("Navigate") && text.contains("Cancel"),
            "footer instructions expected, got:\n{text}"
        );
    }
}
