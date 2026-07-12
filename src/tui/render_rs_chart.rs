use ratatui::{
    text::{Line, Span, Text},
    Frame,
};

use crate::tui::{
    app::App,
    relative_strength::{
        rs_chart::{build_chart, RsAreaSemanticRole},
        rs_time_axis::{build_time_axis, RsTimeLabelRole},
    },
};

const MIN_HEIGHT_WITH_TIME_AXIS: usize = 8;

pub(super) fn render_rs_chart(
    frame: &mut Frame<'_>,
    app: &App,
    security: &crate::Security,
    area: ratatui::layout::Rect,
) {
    let width = area.width.saturating_sub(10) as usize;
    let available_height = area.height.saturating_sub(2) as usize;
    let show_time_axis = available_height >= MIN_HEIGHT_WITH_TIME_AXIS;
    let chart_height = available_height.saturating_sub(usize::from(show_time_axis));
    let cells = app.relative_strength_cells(security);
    let empty = std::array::from_fn(|_| None);
    let chart = build_chart(
        cells.unwrap_or(&empty),
        width,
        chart_height,
        app.relative_strength_scale(security),
    );
    let mut lines = Vec::with_capacity(available_height);
    for (index, row) in chart.rows.iter().enumerate() {
        let label = if index == 0 {
            format!("+{:>4.1} ", chart.scale_pp)
        } else if index == chart.zero_axis_row {
            "  0.0  ".into()
        } else if index + 1 == chart_height {
            format!("-{:>4.1} ", chart.scale_pp)
        } else {
            "       ".into()
        };
        let mut spans = vec![Span::styled(label, app.theme().secondary_text_style())];
        spans.extend(row.iter().map(|cell| {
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
    if show_time_axis {
        lines.push(render_time_axis(
            app,
            chart.visible_start_minute,
            chart.visible_end_minute,
            width,
        ));
    }
    let current = chart
        .latest_value_pp
        .map(|value| format!("RS {value:+.2}pp"))
        .unwrap_or_else(|| "RS --".into());
    let overflow = if chart.overflow_positive {
        " ↑>12pp"
    } else if chart.overflow_negative {
        " ↓>12pp"
    } else {
        ""
    };
    let window = if show_time_axis {
        String::new()
    } else {
        window_hint(chart.visible_start_minute, chart.visible_end_minute)
    };
    let block = ratatui::widgets::Block::default()
        .title(format!(
            "{current}{overflow} | {} | ±{:.1}pp{window}",
            app.relative_strength_benchmark().code,
            chart.scale_pp
        ))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(app.theme().border_style());
    frame.render_widget(
        ratatui::widgets::Paragraph::new(Text::from(lines)).block(block),
        area,
    );
}

fn render_time_axis(
    app: &App,
    start: Option<u16>,
    end: Option<u16>,
    width: usize,
) -> Line<'static> {
    let Some((start, end)) = start.zip(end) else {
        return Line::from(" ".repeat(width + 7));
    };
    let axis = build_time_axis(start, end, width);
    let mut spans = vec![Span::raw("       ")];
    let mut cursor = 0;
    for label in axis.labels {
        if label.x > cursor {
            spans.push(Span::raw(" ".repeat(label.x - cursor)));
        }
        let style = if label.role == RsTimeLabelRole::Current {
            app.theme().primary_text_style()
        } else {
            app.theme().secondary_text_style()
        };
        cursor = label.x + label.text.len();
        spans.push(Span::styled(label.text, style));
    }
    if cursor < width {
        spans.push(Span::raw(" ".repeat(width - cursor)));
    }
    Line::from(spans)
}

fn window_hint(start: Option<u16>, end: Option<u16>) -> String {
    match start.zip(end) {
        Some((start, end)) if start > 0 => {
            format!(" < {}…{}", minute_label(start), minute_label(end))
        }
        _ => String::new(),
    }
}

fn minute_label(index: u16) -> String {
    crate::tui::relative_strength::time::regular_session_minute_to_time(index)
        .map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
        .unwrap_or_else(|| "--:--".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insufficient_height_hides_axis_and_restores_window_hint() {
        let height = 7;
        assert!(height < MIN_HEIGHT_WITH_TIME_AXIS);
        assert_eq!(window_hint(Some(300), Some(389)), " < 14:30…15:59");
    }

    #[test]
    fn sufficient_height_uses_separate_time_axis() {
        let height = 8;
        assert!(height >= MIN_HEIGHT_WITH_TIME_AXIS);
        assert_eq!(window_hint(Some(0), Some(389)), "");
    }
}
