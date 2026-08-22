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
#[path = "render_chart_symbol_picker_tests.rs"]
mod tests;
