use ratatui::{
    layout::Constraint,
    style::{Modifier, Style},
    widgets::{Block, Borders, Cell, Row, Table},
    Frame,
};

use crate::tui::{app::App, us_industry_monitor::IndustryMonitorState};

const CHANGE_WIDTH: u16 = 8;

pub(super) fn render_us_industry_panel(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let title = format!(
        "US Industry Top40 · {}",
        app.us_industry_title_suffix(std::time::Instant::now())
    );
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(app.theme().border_style());
    match app.us_industry_state() {
        IndustryMonitorState::Loading => {
            frame.render_widget(
                ratatui::widgets::Paragraph::new("Loading...")
                    .style(app.theme().pending_style())
                    .block(block),
                area,
            );
        }
        IndustryMonitorState::Error(error) => {
            frame.render_widget(
                ratatui::widgets::Paragraph::new(format!("Unavailable: {error}"))
                    .style(app.theme().error_style())
                    .block(block),
                area,
            );
        }
        IndustryMonitorState::Ready(result) | IndustryMonitorState::Stale { result, .. } => {
            let visible = area.height.saturating_sub(3) as usize;
            let rows = result.entries.iter().take(visible).map(|entry| {
                Row::new(vec![
                    Cell::from(format_change(entry.change_rate))
                        .style(app.theme().change_style(Some(entry.change_rate))),
                    Cell::from(truncate_name(
                        &entry.plate_name,
                        area.width.saturating_sub(CHANGE_WIDTH + 3) as usize,
                    ))
                    .style(app.theme().primary_text_style()),
                ])
            });
            let header = Row::new(vec![Cell::from("Change"), Cell::from("Industry")])
                .style(Style::default().add_modifier(Modifier::BOLD));
            let table = Table::new(rows, [Constraint::Length(CHANGE_WIDTH), Constraint::Min(1)])
                .header(header)
                .block(block);
            frame.render_widget(table, area);
        }
    }
}

fn format_change(value: f64) -> String {
    if value > 0.0 {
        format!("+{value:.2}%")
    } else {
        format!("{value:.2}%")
    }
}

fn truncate_name(value: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let count = value.chars().count();
    if count <= width {
        return value.to_string();
    }
    if width == 1 {
        return "…".into();
    }
    let mut result: String = value.chars().take(width - 1).collect();
    result.push('…');
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_unicode_truncation_are_deterministic() {
        assert_eq!(format_change(1.234), "+1.23%");
        assert_eq!(format_change(-1.234), "-1.23%");
        assert_eq!(format_change(0.0), "0.00%");
        assert_eq!(truncate_name("半导体行业", 4), "半导体…");
    }
}
