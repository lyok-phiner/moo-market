use ratatui::{
    text::{Line, Span, Text},
    Frame,
};

use crate::tui::{
    app::App,
    relative_strength::rs_chart::{build_chart, RsAreaSemanticRole},
};

pub(super) fn render_rs_chart(
    frame: &mut Frame<'_>,
    app: &App,
    security: &crate::Security,
    area: ratatui::layout::Rect,
) {
    let width = area.width.saturating_sub(10) as usize;
    let height = area.height.saturating_sub(2) as usize;
    let cells = app.relative_strength_cells(security);
    let empty = std::array::from_fn(|_| None);
    let chart = build_chart(
        cells.unwrap_or(&empty),
        width,
        height,
        app.relative_strength_scale(security),
    );
    let mut lines = Vec::with_capacity(chart.rows.len());
    for (index, row) in chart.rows.into_iter().enumerate() {
        let label = if index == 0 {
            format!("+{:>4.1} ", chart.scale_pp)
        } else if index == chart.zero_axis_row {
            "  0.0  ".into()
        } else if index + 1 == height {
            format!("-{:>4.1} ", chart.scale_pp)
        } else {
            "       ".into()
        };
        let mut spans = vec![Span::styled(label, app.theme().secondary_text_style())];
        spans.extend(row.into_iter().map(|cell| {
            Span::styled(
                cell.braille.to_string(),
                match cell.role {
                    RsAreaSemanticRole::Positive => app.theme().positive_style(),
                    RsAreaSemanticRole::Negative => app.theme().negative_style(),
                    RsAreaSemanticRole::AxisOnly | RsAreaSemanticRole::Empty => {
                        app.theme().secondary_text_style()
                    }
                },
            )
        }));
        lines.push(Line::from(spans));
    }
    let current = chart
        .latest_value_pp
        .map(|v| format!("RS {v:+.2}pp"))
        .unwrap_or_else(|| "RS --".into());
    let overflow = if chart.overflow_positive {
        " ↑>12pp"
    } else if chart.overflow_negative {
        " ↓>12pp"
    } else {
        ""
    };
    let window = match (chart.visible_start_minute, chart.visible_end_minute) {
        (Some(start), Some(end)) if start > 0 => {
            format!(" < {}…{}", minute_label(start), minute_label(end))
        }
        _ => String::new(),
    };
    let block = ratatui::widgets::Block::default()
        .title(format!(
            "{current}{overflow}{window} vs {}",
            app.relative_strength_benchmark().code
        ))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(app.theme().border_style());
    frame.render_widget(
        ratatui::widgets::Paragraph::new(Text::from(lines)).block(block),
        area,
    );
}

fn minute_label(index: u16) -> String {
    let total = 9 * 60 + 30 + index;
    format!("{:02}:{:02}", total / 60, total % 60)
}
