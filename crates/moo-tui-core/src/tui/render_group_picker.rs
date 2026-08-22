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
#[path = "render_group_picker_tests.rs"]
mod tests;
