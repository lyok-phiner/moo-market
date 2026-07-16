use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    widgets::{Block, Borders, Cell, Row, Table},
    Frame,
};

use crate::tui::{app::App, us_industry_monitor::IndustryMonitorState};

const CHANGE_WIDTH: u16 = 8;
const GAINERS_HEIGHT: u16 = 21;
const LOSERS_HEIGHT: u16 = 11;
const SEPARATOR_HEIGHT: u16 = 1;

pub(super) fn render_us_industry_panel(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let title = app.us_industry_title_suffix(std::time::Instant::now());
    let focused = app.main_panel_focus() == crate::tui::model::MainPanelFocus::Industry;
    let border_style = if focused {
        app.theme().focused_border_style()
    } else {
        app.theme().border_style()
    };
    let block = Block::default()
        .title(ratatui::text::Line::from(title).style(if focused {
            app.theme().title_style()
        } else {
            app.theme().secondary_text_style()
        }))
        .borders(Borders::ALL)
        .border_style(border_style);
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
            let rects = industry_section_rects(inner);
            render_rows(frame, app, rects[0], &result.gainers);
            render_rows(frame, app, rects[2], &result.losers);
        }
    }
}

fn industry_section_rects(area: ratatui::layout::Rect) -> std::rc::Rc<[ratatui::layout::Rect]> {
    let needed = GAINERS_HEIGHT + SEPARATOR_HEIGHT + LOSERS_HEIGHT;
    let constraints: Vec<Constraint> = if area.height >= needed {
        vec![
            Constraint::Length(GAINERS_HEIGHT),
            Constraint::Length(SEPARATOR_HEIGHT),
            Constraint::Length(LOSERS_HEIGHT),
        ]
    } else {
        vec![
            Constraint::Ratio(2, 3),
            Constraint::Length(0),
            Constraint::Ratio(1, 3),
        ]
    };
    Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area)
}

fn render_rows(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
    entries: &[crate::IndustryMonitorEntry],
) {
    let visible = area.height.saturating_sub(1) as usize;
    let is_focused = app.main_panel_focus() == crate::tui::model::MainPanelFocus::Industry;
    let selected = app.selected_industry_for_detail();
    let rows = entries.iter().take(visible).map(|entry| {
        let is_selected =
            is_focused && selected.is_some_and(|selected| selected.plate.code == entry.plate.code);
        let base_style = if is_selected {
            app.theme().selected_style()
        } else {
            app.theme().primary_text_style()
        };
        Row::new(vec![
            Cell::from(format_change(entry.change_rate))
                .style(app.theme().change_style(Some(entry.change_rate))),
            Cell::from(truncate_name(
                &entry.plate_name,
                area.width.saturating_sub(CHANGE_WIDTH + 2) as usize,
            ))
            .style(base_style),
        ])
    });
    let header = Row::new(vec![Cell::from("Change"), Cell::from("Industry")])
        .style(Style::default().add_modifier(Modifier::BOLD));
    frame.render_widget(
        Table::new(rows, [Constraint::Length(CHANGE_WIDTH), Constraint::Min(1)]).header(header),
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
    fn normal_geometry_stacks_sections_with_separator() {
        let rects = industry_section_rects(ratatui::layout::Rect::new(0, 0, 40, 33));
        assert_eq!(rects[0], ratatui::layout::Rect::new(0, 0, 40, 21));
        assert_eq!(rects[1], ratatui::layout::Rect::new(0, 21, 40, 1));
        assert_eq!(rects[2], ratatui::layout::Rect::new(0, 22, 40, 11));
        let short = industry_section_rects(ratatui::layout::Rect::new(0, 0, 40, 12));
        assert!(short[0].width == 40 && short[2].width == 40);
        assert!(short[0].y == 0);
        assert!(short[2].y == short[0].height);
    }
}
