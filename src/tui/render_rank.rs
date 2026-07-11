use ratatui::{
    layout::Constraint,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Row, Table},
    Frame,
};

use crate::{
    tui::{
        app::App,
        period_rank::{PeriodRankPanelState, RankMovement},
    },
    PeriodRankResult,
};

const RANK_WIDTH: usize = 4;
const DETAIL_WIDTH: usize = 2;
const MEMBER_WIDTH: usize = 2;
const LIVE_WIDTH: usize = 5;
const LAST_WIDTH: usize = 10;
const CHANGE_WIDTH: usize = 8;
const MOVE_WIDTH: usize = 18;

pub(super) fn render_rank_panel(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let title = format!(
        "US 5m Top50 · Price >= $10 — {}",
        app.period_rank_title_suffix(std::time::Instant::now())
    );
    match app.period_rank() {
        PeriodRankPanelState::Ready { result, .. } | PeriodRankPanelState::Stale { result, .. } => {
            render_rows(frame, app, area, &title, result)
        }
        PeriodRankPanelState::Loading | PeriodRankPanelState::Error(_) => {
            let rows = std::iter::empty::<Row<'_>>();
            let table = Table::new(rows, constraints())
                .header(header())
                .block(block(title));
            frame.render_widget(table, area);
        }
    }
}

fn render_rows(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
    title: &str,
    result: &PeriodRankResult,
) {
    let rows = result.entries.iter().enumerate().map(|(index, entry)| {
        let selected = app.period_rank_selected() == Some(index);
        let color = change_color(entry.change_ratio);
        let row_style = if selected {
            Style::default().bg(Color::DarkGray)
        } else {
            Style::default()
        };
        Row::new(vec![
            Cell::from(if app.rank_symbol_is_current_detail(&entry.security) {
                "▶"
            } else {
                ""
            }),
            Cell::from(right(&entry.rank.to_string(), RANK_WIDTH)),
            Cell::from(if app.rank_symbol_is_watchlist_member(&entry.security) {
                "W"
            } else {
                ""
            }),
            Cell::from(if app.rank_symbol_is_live(&entry.security) {
                "LIVE"
            } else {
                ""
            }),
            Cell::from(format_symbol(&entry.security)).style(symbol_style(selected)),
            Cell::from(right(&format_price(entry.current_price), LAST_WIDTH))
                .style(direction_style(color, selected)),
            Cell::from(right(&format_percent(entry.change_ratio), CHANGE_WIDTH))
                .style(direction_style(color, selected)),
            Cell::from(right(
                &format_movement(app.period_rank_movement(&entry.security)),
                MOVE_WIDTH,
            )),
        ])
        .style(row_style)
    });
    let table = Table::new(rows, constraints())
        .header(header())
        .block(block(title));
    frame.render_widget(table, area);
}

fn header() -> Row<'static> {
    Row::new(vec![
        Cell::from("▶"),
        Cell::from(right("#", RANK_WIDTH)),
        Cell::from("W"),
        Cell::from("LIVE"),
        Cell::from("Symbol"),
        Cell::from(right("Last", LAST_WIDTH)),
        Cell::from(right("5m%", CHANGE_WIDTH)),
        Cell::from(right("Move", MOVE_WIDTH)),
    ])
    .style(Style::default().add_modifier(Modifier::BOLD))
}

fn constraints() -> [Constraint; 8] {
    [
        Constraint::Length(DETAIL_WIDTH as u16),
        Constraint::Length(RANK_WIDTH as u16),
        Constraint::Length(MEMBER_WIDTH as u16),
        Constraint::Length(LIVE_WIDTH as u16),
        Constraint::Min(10),
        Constraint::Length(LAST_WIDTH as u16),
        Constraint::Length(CHANGE_WIDTH as u16),
        Constraint::Length(MOVE_WIDTH as u16),
    ]
}

fn block(title: impl Into<String>) -> Block<'static> {
    Block::default().title(title.into()).borders(Borders::ALL)
}

fn symbol_style(selected: bool) -> Style {
    let style = Style::default()
        .fg(Color::White)
        .add_modifier(Modifier::BOLD);
    if selected {
        style.bg(Color::DarkGray)
    } else {
        style
    }
}

fn direction_style(color: Color, selected: bool) -> Style {
    let style = Style::default().fg(color);
    if selected {
        style.bg(Color::DarkGray).add_modifier(Modifier::BOLD)
    } else {
        style
    }
}

fn right(value: &str, width: usize) -> String {
    format!("{value:>width$}")
}

fn format_symbol(security: &crate::Security) -> String {
    let market = match &security.market {
        crate::Market::Us => "US".to_string(),
        crate::Market::Hk => "HK".to_string(),
        crate::Market::Cn => "CN".to_string(),
        crate::Market::Unknown(value) => value.clone(),
    };
    format!("{market}.{}", security.code)
}

fn format_price(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.2}")
    } else {
        "-".into()
    }
}

fn format_percent(value: f64) -> String {
    if !value.is_finite() {
        return "-".into();
    }
    if value > 0.0 {
        format!("+{value:.2}%")
    } else {
        format!("{value:.2}%")
    }
}

fn format_movement(movement: RankMovement) -> String {
    match movement {
        RankMovement::New { current } => format!("NEW → {current}"),
        RankMovement::Up { previous, current } => {
            format!("{previous} → {current} ↑{}", previous - current)
        }
        RankMovement::Down { previous, current } => {
            format!("{previous} → {current} ↓{}", current - previous)
        }
        RankMovement::Unchanged { rank } => format!("{rank} → {rank} -"),
    }
}

fn change_color(value: f64) -> Color {
    if value > 0.0 {
        Color::Green
    } else if value < 0.0 {
        Color::Red
    } else {
        Color::Gray
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_title_displays_price_minimum() {
        assert!("US 5m Top50 · Price >= $10".contains("Price >= $10"));
    }

    #[test]
    fn rank_percent_uses_signed_fixed_width_format() {
        assert_eq!(format_percent(1.234), "+1.23%");
        assert_eq!(format_percent(-1.234), "-1.23%");
        assert_eq!(format_percent(0.0), "0.00%");
        assert_eq!(right("+1.23%", CHANGE_WIDTH), "  +1.23%");
        assert_eq!(format_movement(RankMovement::New { current: 4 }), "NEW → 4");
        assert_eq!(
            format_movement(RankMovement::Up {
                previous: 5,
                current: 2
            }),
            "5 → 2 ↑3"
        );
        assert_eq!(
            format_movement(RankMovement::Down {
                previous: 2,
                current: 4
            }),
            "2 → 4 ↓2"
        );
        assert_eq!(
            format_movement(RankMovement::Unchanged { rank: 3 }),
            "3 → 3 -"
        );
    }
}
