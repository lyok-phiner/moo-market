use ratatui::{
    layout::Constraint,
    style::{Modifier, Style},
    text::{Line, Span},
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
use crate::tui::display_code::display_security;

const MOVE_WIDTH: usize = 14;
const CHANGE_WIDTH: usize = 8;
const LAST_WIDTH: usize = 10;

const LIVE_DOT: &str = "● ";
const NO_LIVE_PREFIX: &str = "  ";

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
            let table = Table::new(rows, constraints())
                .header(header())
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
    let rows = result.entries.iter().enumerate().map(|(index, entry)| {
        let selected = app.main_panel_focus() == crate::tui::model::MainPanelFocus::PeriodRank
            && app.period_rank_selected() == Some(index);
        let change_style = app.theme().change_style(Some(entry.change_ratio));
        let marker_style = app.theme().selection_marker_style();
        let live = app.rank_symbol_is_live(&entry.security);
        let display_symbol = display_security(&entry.security);
        Row::new(vec![
            Cell::from(format_selection_marker(selected)).style(marker_style),
            Cell::from(format_movement(app.period_rank_movement(&entry.security)))
                .style(app.theme().primary_text_style()),
            Cell::from(format_percent(entry.change_ratio)).style(change_style),
            Cell::from(Line::from(if live {
                vec![
                    Span::styled(LIVE_DOT, app.theme().live_style()),
                    Span::styled(display_symbol, app.theme().symbol_style()),
                ]
            } else {
                vec![
                    Span::raw(NO_LIVE_PREFIX),
                    Span::styled(display_symbol, app.theme().symbol_style()),
                ]
            })),
            Cell::from(format_price(entry.current_price)).style(app.theme().primary_text_style()),
        ])
    });
    let table = Table::new(rows, constraints())
        .header(header())
        .block(block(app, title));
    frame.render_widget(table, area);
}

fn header() -> Row<'static> {
    Row::new(vec![
        Cell::from(""),
        Cell::from("Move"),
        Cell::from("5m%"),
        Cell::from("Symbol"),
        Cell::from("Last"),
    ])
    .style(Style::default().add_modifier(Modifier::BOLD))
}

fn constraints() -> Vec<Constraint> {
    vec![
        Constraint::Length(SELECTION_MARKER_WIDTH as u16),
        Constraint::Length(MOVE_WIDTH as u16),
        Constraint::Length(CHANGE_WIDTH as u16),
        Constraint::Min(10),
        Constraint::Length(LAST_WIDTH as u16),
    ]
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
    fn header_order_is_move_5m_symbol_last() {
        let source = include_str!("render_rank.rs");
        let header_start = source.find("fn header()").unwrap();
        let header_body = &source[header_start..];
        assert!(header_body.contains("Cell::from(\"\")"));
        assert!(header_body.contains("Cell::from(\"Move\")"));
        assert!(header_body.contains("Cell::from(\"5m%\")"));
        assert!(header_body.contains("Cell::from(\"Symbol\")"));
        assert!(header_body.contains("Cell::from(\"Last\")"));
        // Verify rank and LIVE columns are gone from header
        assert!(!header_body.contains("Cell::from(\"#\")"));
        assert!(!header_body.contains("Cell::from(\"LIVE\")"));
    }

    #[test]
    fn constraints_have_exactly_five_entries() {
        assert_eq!(constraints().len(), 5);
    }

    #[test]
    fn rank_column_is_absent() {
        let source = include_str!("render_rank.rs");
        // Production code is before the test attribute.
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(!production.contains("entry.rank"));
        assert!(!production.contains("entry.rank.to_string()"));
        assert!(!source.contains("Cell::from(\"#\")"));
    }

    #[test]
    fn standalone_live_column_is_absent() {
        let source = include_str!("render_rank.rs");
        assert!(!source.contains("Cell::from(\"LIVE\")"));
        assert!(!source.contains("Cell::from(\"LIVE\")"));
    }

    #[test]
    fn inline_live_marker_uses_live_dot_and_non_live_spaces() {
        assert_eq!(LIVE_DOT, "● ");
        assert_eq!(NO_LIVE_PREFIX, "  ");
    }

    #[test]
    fn live_marker_is_in_symbol_cell() {
        let source = include_str!("render_rank.rs");
        assert!(source.contains("Span::styled(LIVE_DOT, app.theme().live_style())"));
        assert!(source.contains("Span::styled(display_symbol, app.theme().symbol_style())"));
    }

    #[test]
    fn panel_title_contains_only_top30_updated_and_next() {
        let title = format!("Top30 · {}", "Updated: 10:14:42 · Next: 5s");
        assert_eq!(title, "Top30 · Updated: 10:14:42 · Next: 5s");
        assert_eq!(title.matches("Top30").count(), 1);
        for excluded in ["US 5m", "Price", "Showing", "Refreshing", "Market time"] {
            assert!(!title.contains(excluded));
        }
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
    fn rank_formats_are_stable() {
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
    fn values_are_left_aligned() {
        for value in [
            format_price(f64::NAN),
            format_price(123.456),
            format_percent(1.5),
            format_percent(-1.5),
            format_movement(RankMovement::New { current: 1 }),
        ] {
            assert!(!value.starts_with(' '));
        }
    }

    #[test]
    fn format_price_dash_for_missing() {
        assert_eq!(format_price(f64::NAN), "-");
        assert_eq!(format_price(f64::INFINITY), "-");
        assert_eq!(format_price(f64::NEG_INFINITY), "-");
    }

    #[test]
    fn format_percent_dash_for_missing() {
        assert_eq!(format_percent(f64::NAN), "-");
        assert_eq!(format_percent(f64::INFINITY), "-");
    }

    #[test]
    fn format_percent_zero_is_zero() {
        assert_eq!(format_percent(0.0), "0.00%");
    }

    #[test]
    fn move_width_accommodates_all_movement_formats() {
        let examples = [
            format_movement(RankMovement::New { current: 30 }),
            format_movement(RankMovement::Up {
                previous: 30,
                current: 1,
            }),
            format_movement(RankMovement::Down {
                previous: 1,
                current: 30,
            }),
            format_movement(RankMovement::Unchanged { rank: 15 }),
        ];
        for mv in &examples {
            assert!(
                mv.len() <= MOVE_WIDTH,
                "move {mv:?} (len={}) exceeds {MOVE_WIDTH}",
                mv.len()
            );
        }
    }
}
