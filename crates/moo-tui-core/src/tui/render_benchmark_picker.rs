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

pub(crate) fn render(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let Some(picker) = app.benchmark_picker_state() else {
        return;
    };
    let width = area.width.clamp(34, 64);
    let height = area.height.clamp(10, 20);
    let modal = Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    );
    let inner_height = height.saturating_sub(2) as usize;
    let page_size = inner_height.saturating_sub(6).max(1);
    let max_offset = picker.items.len().saturating_sub(page_size);
    let offset = picker
        .selected_index
        .saturating_sub(page_size.saturating_sub(1))
        .min(max_offset);
    let end = (offset + page_size).min(picker.items.len());

    tracing::info!(
        target: "tui_render_trace",
        event = "BENCHMARK_OVERLAY_RENDER",
        x = modal.x,
        y = modal.y,
        width = modal.width,
        height = modal.height,
        selected_index = picker.selected_index,
        visible_start = offset,
        visible_end = end,
        "benchmark overlay rendered"
    );
    frame.render_widget(Clear, modal);
    let mut lines = vec![
        Line::from(format!("RS Benchmark for {}", picker.symbol)),
        Line::from(format!("Current effective: {}", picker.effective)),
        Line::from(format!("Source: {}", picker.source)),
        Line::from(format!("Default: {}", picker.default_benchmark)),
    ];
    for (index, item) in picker.items[offset..end].iter().enumerate() {
        let absolute = offset + index;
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
    lines.push(Line::from(""));
    lines.push(Line::from("↑/↓ Navigate    Enter Apply    Esc Cancel"));
    frame.render_widget(
        Paragraph::new(lines)
            .style(app.theme().surface_style(SurfaceRole::Popup))
            .wrap(Wrap { trim: true })
            .block(popup_block(app.theme(), "RS Benchmark Picker")),
        modal,
    );
}

#[cfg(test)]
mod tests {
    use crate::tui::model::build_benchmark_picker;

    #[test]
    fn modal_page_keeps_selected_row_visible() {
        let mut picker = build_benchmark_picker("US.GTLB", "US.IGV", "US.IGV");
        picker.selected_index = picker.items.len().saturating_sub(1);
        let state = &picker;
        let page_size = 14usize;
        let offset = state
            .selected_index
            .saturating_sub(page_size - 1)
            .min(state.items.len().saturating_sub(page_size));
        assert!(state.selected_index >= offset);
        assert!(state.selected_index < (offset + page_size).min(state.items.len()));
    }

    #[test]
    fn picker_rows_keep_label_and_internal_value_identical() {
        let picker = build_benchmark_picker("US.GTLB", "US.IGV", "US.IGV");
        for item in picker.items {
            if item.label.starts_with("Use default") {
                assert_eq!(item.benchmark, "US.IGV");
            } else {
                assert_eq!(item.label, item.benchmark);
            }
        }
    }
}
