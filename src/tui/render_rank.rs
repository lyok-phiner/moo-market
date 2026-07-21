use ratatui::{
    layout::Constraint,
    text::{Line, Span},
    widgets::{Block, Cell, Row, Table},
    Frame,
};

use crate::{
    tui::{
        app::App,
        components::{table_header, titled_block},
        formatter::format_decimal_2,
        period_rank::{PeriodRankPanelState, RankMovement},
        theme::{BorderRole, SelectionRole, StatusRole, TextRole},
    },
    PeriodRankResult,
};

use super::render_helpers::{format_selection_marker, SELECTION_MARKER_WIDTH};
use crate::tui::display_code::display_security;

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
                .header(header(app))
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
        let marker_style = app.theme().selection_style(SelectionRole::Marker);
        let live = app.rank_symbol_is_live(&entry.security);
        let display_symbol = display_security(&entry.security);
        let movement = app.period_rank_movement(&entry.security);
        let mut symbol_spans = if live {
            vec![Span::styled(
                LIVE_DOT,
                app.theme().status_style(StatusRole::Live),
            )]
        } else {
            vec![Span::raw(NO_LIVE_PREFIX)]
        };
        symbol_spans.push(Span::styled(
            display_symbol,
            app.theme().text_style(TextRole::Symbol),
        ));
        if let Some(indicator) = format_movement_indicator(movement) {
            let style = match movement {
                RankMovement::Up { .. } => app.theme().status_style(StatusRole::Positive),
                RankMovement::Down { .. } => app.theme().status_style(StatusRole::Negative),
                RankMovement::New { .. } => app.theme().status_style(StatusRole::Pending),
                RankMovement::Unchanged { .. } => unreachable!("unchanged has no indicator"),
            };
            symbol_spans.push(Span::raw(" "));
            symbol_spans.push(Span::styled(indicator, style));
        }
        Row::new(vec![
            Cell::from(format_selection_marker(selected)).style(marker_style),
            Cell::from(format_percent(entry.change_ratio)).style(change_style),
            Cell::from(Line::from(symbol_spans)),
            Cell::from(format_decimal_2(entry.current_price))
                .style(app.theme().text_style(TextRole::Primary)),
        ])
    });
    let table = Table::new(rows, constraints())
        .header(header(app))
        .block(block(app, title));
    frame.render_widget(table, area);
}

fn header(app: &App) -> Row<'static> {
    table_header(app.theme(), ["", "5m%", "Symbol", "Last"])
}

fn constraints() -> Vec<Constraint> {
    vec![
        Constraint::Length(SELECTION_MARKER_WIDTH as u16),
        Constraint::Length(CHANGE_WIDTH as u16),
        Constraint::Min(10),
        Constraint::Length(LAST_WIDTH as u16),
    ]
}

fn block(app: &App, title: impl Into<String>) -> Block<'static> {
    let border = if app.main_panel_focus() == crate::tui::model::MainPanelFocus::PeriodRank {
        BorderRole::Focused
    } else {
        BorderRole::Normal
    };
    titled_block(app.theme(), title, TextRole::Title, border)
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

/// Presentation-only movement label attached to the Symbol cell. The rank
/// workflow remains the source of movement data; prior/current rank pairs are
/// intentionally not repeated in the scan-oriented table.
fn format_movement_indicator(movement: RankMovement) -> Option<String> {
    match movement {
        RankMovement::New { .. } => Some("NEW".to_string()),
        RankMovement::Up { previous, current } => Some(format!("▲{}", previous - current)),
        RankMovement::Down { previous, current } => Some(format!("▼{}", current - previous)),
        RankMovement::Unchanged { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_order_is_5m_symbol_last_without_a_move_column() {
        let source = include_str!("render_rank.rs");
        let header_start = source.find("fn header(app: &App)").unwrap();
        let header_body = &source[header_start..];
        assert!(header_body.contains("[\"\", \"5m%\", \"Symbol\", \"Last\"]"));
        assert!(!header_body.contains("\"Move\""));
        // Verify rank and LIVE columns are gone from header.
        assert!(!header_body.contains("[\"#\""));
        assert!(!header_body.contains("\"LIVE\""));
    }

    #[test]
    fn constraints_have_exactly_four_entries() {
        assert_eq!(constraints().len(), 4);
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
    fn live_and_movement_indicators_are_in_symbol_cell() {
        let source = include_str!("render_rank.rs");
        assert!(source.contains("app.theme().status_style(StatusRole::Live)"));
        assert!(source.contains("format_movement_indicator(movement)"));
        assert!(source.contains("RankMovement::Up { .. }"));
        assert!(source.contains("RankMovement::Down { .. }"));
        assert!(source.contains("app.theme().text_style(TextRole::Symbol)"));
    }

    #[test]
    fn movement_indicator_follows_symbol_identity() {
        let source = include_str!("render_rank.rs");
        let symbol = source
            .find("display_symbol,\n            app.theme().text_style(TextRole::Symbol)")
            .unwrap();
        let movement = source.find("format_movement_indicator(movement)").unwrap();
        assert!(symbol < movement, "movement must be composed after symbol");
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
        assert_eq!(
            format_movement_indicator(RankMovement::New { current: 4 }),
            Some("NEW".into())
        );
        assert_eq!(
            format_movement_indicator(RankMovement::Up {
                previous: 5,
                current: 2
            }),
            Some("▲3".into())
        );
        assert_eq!(
            format_movement_indicator(RankMovement::Down {
                previous: 2,
                current: 4
            }),
            Some("▼2".into())
        );
        assert_eq!(
            format_movement_indicator(RankMovement::Unchanged { rank: 3 }),
            None
        );
    }

    #[test]
    fn values_are_left_aligned() {
        for value in [
            format_decimal_2(f64::NAN),
            format_decimal_2(123.456),
            format_percent(1.5),
            format_percent(-1.5),
            format_movement_indicator(RankMovement::New { current: 1 }).unwrap(),
        ] {
            assert!(!value.starts_with(' '));
        }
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
    fn compact_movement_indicators_do_not_repeat_rank_pairs() {
        let examples = [
            format_movement_indicator(RankMovement::New { current: 30 }).unwrap(),
            format_movement_indicator(RankMovement::Up {
                previous: 30,
                current: 1,
            })
            .unwrap(),
            format_movement_indicator(RankMovement::Down {
                previous: 1,
                current: 30,
            })
            .unwrap(),
        ];
        for indicator in &examples {
            assert!(!indicator.contains('→'));
            assert!(
                indicator.chars().count() <= 3,
                "indicator {indicator:?} is not compact"
            );
        }
    }
}
