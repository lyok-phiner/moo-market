use ratatui::{
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::tui::{
    app::App,
    components::popup_block,
    theme::{SelectionRole, SurfaceRole, TextRole},
};

pub(super) fn render(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let Some(picker) = app.benchmark_picker_state() else {
        return;
    };
    let lines: Vec<Line> = picker
        .visible_items()
        .enumerate()
        .map(|(index, item)| {
            let marker = if index == picker.selected_index {
                "▶ "
            } else {
                "  "
            };
            let style = if index == picker.selected_index {
                app.theme().selection_style(SelectionRole::Marker)
            } else {
                app.theme().text_style(TextRole::Primary)
            };
            Line::from(Span::styled(format!("{marker}{}", item.label), style))
        })
        .collect();
    let text = Paragraph::new(lines)
        .style(app.theme().surface_style(SurfaceRole::Popup))
        .wrap(Wrap { trim: true })
        .block(popup_block(
            app.theme(),
            format!(
                "Relative Strength Benchmark · {} · {}{}",
                crate::api::helpers::format_symbol(&picker.subject),
                if picker.search_active {
                    "Search: "
                } else {
                    "Filter: "
                },
                if picker.search_active {
                    format!("{}_", picker.query)
                } else {
                    format!(
                        "{} · / Search · ↑/↓ Move · Enter Apply · Esc Cancel",
                        picker.query
                    )
                },
            ),
        ));
    frame.render_widget(text, area);
}
