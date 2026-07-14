use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    widgets::{Block, Borders, Cell, Row, Table},
    Frame,
};

use crate::tui::{app::App, us_industry_monitor::IndustryMonitorState};

const RANK_WIDTH: u16 = 4;
const CHANGE_WIDTH: u16 = 8;
const GAINERS_FULL_HEIGHT: u16 = 22;
const LOSERS_FULL_HEIGHT: u16 = 12;

pub(super) fn render_us_industry_panel(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let title = app.us_industry_title_suffix(std::time::Instant::now());
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(app.theme().border_style());
    match app.us_industry_state() {
        IndustryMonitorState::Loading => frame.render_widget(
            ratatui::widgets::Paragraph::new("Loading...")
                .style(app.theme().pending_style())
                .block(block),
            area,
        ),
        IndustryMonitorState::Error(error) => frame.render_widget(
            ratatui::widgets::Paragraph::new(format!("Unavailable: {error}"))
                .style(app.theme().error_style())
                .block(block),
            area,
        ),
        IndustryMonitorState::Ready(result) | IndustryMonitorState::Stale { result, .. } => {
            let inner = block.inner(area);
            frame.render_widget(block, area);
            let sections = industry_section_rects(inner);
            render_ranking(frame, app, sections[0], "Gainers Top20", &result.gainers);
            render_ranking(frame, app, sections[1], "Losers Top10", &result.losers);
        }
    }
}

fn industry_section_rects(area: ratatui::layout::Rect) -> std::rc::Rc<[ratatui::layout::Rect]> {
    let constraints = if area.height >= GAINERS_FULL_HEIGHT + LOSERS_FULL_HEIGHT {
        vec![
            Constraint::Length(GAINERS_FULL_HEIGHT),
            Constraint::Length(LOSERS_FULL_HEIGHT),
        ]
    } else {
        vec![Constraint::Ratio(2, 3), Constraint::Ratio(1, 3)]
    };
    Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area)
}

fn render_ranking(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
    title: &str,
    entries: &[crate::IndustryMonitorEntry],
) {
    let visible = area.height.saturating_sub(2) as usize;
    let rows = entries
        .iter()
        .take(visible)
        .enumerate()
        .map(|(index, entry)| {
            Row::new(vec![
                Cell::from(format!("{}", index + 1)).style(app.theme().secondary_text_style()),
                Cell::from(format_change(entry.change_rate))
                    .style(app.theme().change_style(Some(entry.change_rate))),
                Cell::from(truncate_name(
                    &entry.plate_name,
                    area.width.saturating_sub(RANK_WIDTH + CHANGE_WIDTH + 3) as usize,
                ))
                .style(app.theme().primary_text_style()),
            ])
        });
    let header = Row::new(vec![
        Cell::from("#"),
        Cell::from("Change"),
        Cell::from("Industry"),
    ])
    .style(Style::default().add_modifier(Modifier::BOLD));
    frame.render_widget(
        Table::new(
            rows,
            [
                Constraint::Length(RANK_WIDTH),
                Constraint::Length(CHANGE_WIDTH),
                Constraint::Min(1),
            ],
        )
        .header(header)
        .block(Block::default().title(title).borders(Borders::LEFT)),
        area,
    );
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
        assert_eq!(truncate_name("半导体行业", 4), "半导体…");
    }

    #[test]
    fn normal_geometry_stacks_full_sections_and_short_geometry_stays_vertical() {
        let full = industry_section_rects(ratatui::layout::Rect::new(0, 0, 40, 34));
        assert_eq!(full[0], ratatui::layout::Rect::new(0, 0, 40, 22));
        assert_eq!(full[1], ratatui::layout::Rect::new(0, 22, 40, 12));
        let short = industry_section_rects(ratatui::layout::Rect::new(0, 0, 40, 15));
        assert_eq!(short[0].y, 0);
        assert_eq!(short[1].y, short[0].height);
        assert_eq!(short[0].width, 40);
        assert_eq!(short[1].width, 40);
    }
}
