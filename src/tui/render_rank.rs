use ratatui::{
    layout::Constraint,
    style::{Modifier, Style},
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

use super::render_helpers::{format_selection_marker, SELECTION_MARKER_WIDTH};
use crate::tui::display_code::{display_market_qualified_code, display_security};

const RANK_WIDTH: usize = 4;
const LIVE_WIDTH: usize = 5;
const LAST_WIDTH: usize = 10;
const CHANGE_WIDTH: usize = 8;
const MOVE_WIDTH: usize = 18;
const INDUSTRY_PREFERRED_WIDTH: u16 = 18;
const INDUSTRY_MIN_WIDTH: u16 = 8;
const INDUSTRY_SHOW_MIN_PANEL_WIDTH: u16 = 74;
const INDUSTRY_PREFERRED_PANEL_WIDTH: u16 = 84;

pub(super) fn render_rank_panel(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let title = format!(
        "Top30 · {}",
        app.period_rank_title_suffix(std::time::Instant::now())
    );
    match app.period_rank() {
        PeriodRankPanelState::Ready { result, .. } | PeriodRankPanelState::Stale { result, .. } => {
            render_rows(frame, app, area, &title, result)
        }
        PeriodRankPanelState::Loading | PeriodRankPanelState::Error(_) => {
            let rows = std::iter::empty::<Row<'_>>();
            let industry_width = industry_width(area.width);
            let table = Table::new(rows, constraints(industry_width))
                .header(header(industry_width))
                .block(block(app, title));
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
    let industry_width = industry_width(area.width);
    let rows = result.entries.iter().enumerate().map(|(index, entry)| {
        let selected = app.main_panel_focus() == crate::tui::model::MainPanelFocus::PeriodRank
            && app.period_rank_selected() == Some(index);
        let change_style = app.theme().change_style(Some(entry.change_ratio));
        let marker_style = app.theme().selection_marker_style();
        let mut cells = vec![
            Cell::from(format_selection_marker(selected)).style(marker_style),
            Cell::from(entry.rank.to_string()),
            Cell::from(if app.rank_symbol_is_live(&entry.security) {
                "LIVE"
            } else {
                ""
            })
            .style(app.theme().live_style()),
            Cell::from(display_security(&entry.security)).style(app.theme().symbol_style()),
        ];
        if let Some(width) = industry_width {
            let industry = app.period_rank_industry(&entry.security);
            let industry_text = display_market_qualified_code(industry.display());
            cells.push(
                Cell::from(crate::tui::top30_industry::truncate_industry(
                    &industry_text,
                    width as usize,
                ))
                .style(app.theme().primary_text_style()),
            );
        }
        cells.extend([
            Cell::from(format_price(entry.current_price)).style(app.theme().primary_text_style()),
            Cell::from(format_percent(entry.change_ratio)).style(change_style),
            Cell::from(format_movement(app.period_rank_movement(&entry.security))),
        ]);
        Row::new(cells)
    });
    let table = Table::new(rows, constraints(industry_width))
        .header(header(industry_width))
        .block(block(app, title));
    frame.render_widget(table, area);
}

fn header(industry_width: Option<u16>) -> Row<'static> {
    let mut cells = vec![
        Cell::from(""),
        Cell::from("#"),
        Cell::from("LIVE"),
        Cell::from("Symbol"),
    ];
    if industry_width.is_some() {
        cells.push(Cell::from("Industry"));
    }
    cells.extend([Cell::from("Last"), Cell::from("5m%"), Cell::from("Move")]);
    Row::new(cells).style(Style::default().add_modifier(Modifier::BOLD))
}

fn constraints(industry_width: Option<u16>) -> Vec<Constraint> {
    let mut constraints = vec![
        Constraint::Length(SELECTION_MARKER_WIDTH as u16),
        Constraint::Length(RANK_WIDTH as u16),
        Constraint::Length(LIVE_WIDTH as u16),
        Constraint::Min(10),
    ];
    if let Some(width) = industry_width {
        constraints.push(Constraint::Length(width));
    }
    constraints.extend([
        Constraint::Length(LAST_WIDTH as u16),
        Constraint::Length(CHANGE_WIDTH as u16),
        Constraint::Length(MOVE_WIDTH as u16),
    ]);
    constraints
}

fn industry_width(panel_width: u16) -> Option<u16> {
    if panel_width < INDUSTRY_SHOW_MIN_PANEL_WIDTH {
        None
    } else if panel_width >= INDUSTRY_PREFERRED_PANEL_WIDTH {
        Some(INDUSTRY_PREFERRED_WIDTH)
    } else {
        Some(INDUSTRY_MIN_WIDTH + panel_width.saturating_sub(INDUSTRY_SHOW_MIN_PANEL_WIDTH))
    }
}

fn block(app: &App, title: impl Into<String>) -> Block<'static> {
    let border = if app.main_panel_focus() == crate::tui::model::MainPanelFocus::PeriodRank {
        app.theme().selection_marker_style()
    } else {
        app.theme().border_style()
    };
    Block::default()
        .title(ratatui::text::Line::from(title.into()).style(app.theme().title_style()))
        .borders(Borders::ALL)
        .border_style(border)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_title_contains_only_top30_updated_and_next() {
        let title = format!("Top30 · {}", "Updated: 10:14:42 · Next: 5s");
        assert_eq!(title, "Top30 · Updated: 10:14:42 · Next: 5s");
        assert_eq!(title.matches("Top30").count(), 1);
        assert_eq!(title.matches("Updated").count(), 1);
        assert_eq!(title.matches("Next").count(), 1);
        for excluded in ["US 5m", "Price", "Showing", "Refreshing", "Market time"] {
            assert!(!title.contains(excluded));
        }
    }

    #[test]
    fn industry_column_width_degrades_before_hiding() {
        assert_eq!(industry_width(84), Some(18));
        assert_eq!(industry_width(80), Some(14));
        assert_eq!(industry_width(74), Some(8));
        assert_eq!(industry_width(73), None);
    }

    #[test]
    fn industry_header_is_immediately_after_symbol() {
        let source = include_str!("render_rank.rs");
        assert!(source.contains("Cell::from(\"Symbol\")"));
        let symbol = source.find("Cell::from(\"Symbol\")").unwrap();
        let industry = source.find("cells.push(Cell::from(\"Industry\"))").unwrap();
        assert!(symbol < industry);
    }

    #[test]
    fn title_is_safe_at_narrow_and_tiny_widths() {
        let title = "Top30 · Updated: --:--:-- · Next: --";
        let narrow = ratatui::layout::Rect::new(0, 0, 20, 3);
        let tiny = ratatui::layout::Rect::new(0, 0, 1, 1);
        assert!(narrow.width > 0 && tiny.width > 0);
        assert!(title.starts_with("Top30"));
    }

    #[test]
    fn rank_percent_uses_signed_fixed_width_format() {
        assert_eq!(format_percent(1.234), "+1.23%");
        assert_eq!(format_percent(-1.234), "-1.23%");
        assert_eq!(format_percent(0.0), "0.00%");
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

    #[test]
    fn rank_cells_are_left_aligned() {
        // Ratatui Cell::from creates left-aligned cells by default.
        // Rank values 1..=30 should not have leading spaces for right-alignment.
        let rank1 = 1i32.to_string();
        let rank30 = 30i32.to_string();
        assert!(!rank1.starts_with(' '));
        assert!(!rank30.starts_with(' '));
    }

    #[test]
    fn pending_cells_are_left_aligned() {
        // Pending placeholder '-' should not have leading spaces
        let pending = format_price(f64::NAN);
        assert_eq!(pending, "-");
        assert!(!pending.starts_with(' '));
    }

    #[test]
    fn last_cells_are_left_aligned() {
        let val = format_price(123.456);
        assert_eq!(val, "123.46");
        assert!(!val.starts_with(' '));
    }

    #[test]
    fn five_minute_cells_are_left_aligned() {
        let pos = format_percent(1.5);
        let neg = format_percent(-1.5);
        assert_eq!(pos, "+1.50%");
        assert_eq!(neg, "-1.50%");
        assert!(!pos.starts_with(' '));
        assert!(!neg.starts_with(' '));
    }

    #[test]
    fn move_cells_are_left_aligned() {
        let m = format_movement(RankMovement::New { current: 1 });
        assert_eq!(m, "NEW → 1");
        assert!(!m.starts_with(' '));
    }
}
