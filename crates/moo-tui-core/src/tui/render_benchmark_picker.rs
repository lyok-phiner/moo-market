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

pub(crate) fn render(frame: &mut Frame<'_>, app: &App, modal: Rect) {
    let Some(picker) = app.benchmark_picker_state() else {
        return;
    };
    let inner_height = modal.height.saturating_sub(2) as usize;
    let page_size = inner_height.saturating_sub(6).max(1);
    let max_offset = picker.items.len().saturating_sub(page_size);
    let offset = picker
        .selected_index
        .saturating_sub(page_size.saturating_sub(1))
        .min(max_offset);
    let end = (offset + page_size).min(picker.items.len());

    // Observability governance: renderer diagnostics must be env-gated
    // (default-off), matching render.rs's MOO_TRACE_RENDER convention.
    let trace_enabled = std::env::var("MOO_TRACE_RENDER")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
    if trace_enabled {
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
    }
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
    use crate::tui::chart_view::ChartSlot;
    use crate::tui::model::build_benchmark_picker;

    #[test]
    fn modal_page_keeps_selected_row_visible() {
        let mut picker = build_benchmark_picker("US.GTLB", "US.IGV", "US.IGV", ChartSlot::A);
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
        let picker = build_benchmark_picker("US.GTLB", "US.IGV", "US.IGV", ChartSlot::A);
        for item in picker.items {
            if item.label.starts_with("Use default") {
                assert_eq!(item.benchmark, "US.IGV");
            } else {
                assert_eq!(item.label, item.benchmark);
            }
        }
    }
}
