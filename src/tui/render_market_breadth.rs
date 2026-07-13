use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::tui::market_breadth::{
    calculate_percentages, format_range_label, format_title, MarketBreadthState,
    MarketBreadthWorkflow,
};

use crate::tui::theme::TuiTheme;

/// Minimum width to show the breadth panel at all.
pub const BREADTH_MIN_WIDTH: u16 = 60;

/// Width threshold for switching to compact mode.
pub const BREADTH_COMPACT_WIDTH: u16 = 80;

/// Render the market breadth panel.
/// Returns true if the panel was rendered, false if hidden.
pub fn render_market_breadth_panel(
    frame: &mut Frame<'_>,
    area: Rect,
    workflow: &MarketBreadthWorkflow,
    theme: &TuiTheme,
) -> bool {
    if area.width < BREADTH_MIN_WIDTH {
        return false;
    }

    let title = format_title(
        &workflow.received_at_label,
        &workflow.state,
        workflow.refresh_in_flight,
        workflow.consecutive_failures,
    );

    let is_wide = area.width >= BREADTH_COMPACT_WIDTH;

    match &workflow.state {
        MarketBreadthState::Loading => {
            let block = Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(theme.border_style());
            let inner = block.inner(area);
            frame.render_widget(block, area);
            let text = Paragraph::new("Loading US market breadth...").style(theme.pending_style());
            frame.render_widget(text, inner);
            true
        }
        MarketBreadthState::Ready(snapshot) | MarketBreadthState::Stale { last: snapshot, .. } => {
            let border_style = if workflow.state.is_stale() {
                theme.warning_style()
            } else {
                theme.border_style()
            };
            let percentages = calculate_percentages(snapshot);
            let lines = if is_wide {
                build_wide_lines(snapshot, &percentages, theme)
            } else {
                build_compact_lines(snapshot, &percentages, theme)
            };
            let paragraph = Paragraph::new(ratatui::text::Text::from(lines)).block(
                Block::default()
                    .title(title.to_string())
                    .borders(Borders::ALL)
                    .border_style(border_style),
            );
            frame.render_widget(paragraph, area);
            true
        }
        MarketBreadthState::Error(msg) => {
            let block = Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(theme.error_style());
            let inner = block.inner(area);
            frame.render_widget(block, area);
            let text = Paragraph::new(format!("Market breadth unavailable: {msg}"))
                .style(theme.error_style());
            frame.render_widget(text, inner);
            true
        }
    }
}

fn build_wide_lines<'a>(
    snapshot: &'a crate::MarketBreadthSnapshot,
    percentages: &'a [crate::tui::market_breadth::RangePercentage],
    theme: &'a TuiTheme,
) -> Vec<Line<'a>> {
    let mut range_spans = vec![Span::styled(
        "Range  ",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    for r in &snapshot.ranges {
        let label = format_range_label(r);
        let color = range_color(theme, r);
        range_spans.push(Span::styled(
            format!("{:>8} ", label),
            Style::default().fg(color),
        ));
    }

    let mut count_spans = vec![Span::styled(
        "Count  ",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    for r in &snapshot.ranges {
        let color = range_color(theme, r);
        count_spans.push(Span::styled(
            format!("{:>8} ", r.stock_count),
            Style::default().fg(color),
        ));
    }

    let mut share_spans = vec![Span::styled(
        "Share  ",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    for (pct, r) in percentages.iter().zip(snapshot.ranges.iter()) {
        let color = range_color(theme, r);
        let text = match pct.percentage {
            Some(v) => format!("{:.1}%", v),
            None => "--".to_string(),
        };
        share_spans.push(Span::styled(
            format!("{:>8} ", text),
            Style::default().fg(color),
        ));
    }

    vec![
        Line::from(range_spans),
        Line::from(count_spans),
        Line::from(share_spans),
    ]
}

fn build_compact_lines<'a>(
    snapshot: &'a crate::MarketBreadthSnapshot,
    percentages: &'a [crate::tui::market_breadth::RangePercentage],
    theme: &'a TuiTheme,
) -> Vec<Line<'a>> {
    // Compact format: one line per range-group: "<-7%:42(0.8%) -7~-5%:86(1.7%) ..."
    // Split into two logical halves to avoid wrapping on medium terminals
    let ranges = &snapshot.ranges;
    let mid = ranges.len() / 2 + ranges.len() % 2;

    let mut line1 = vec![Span::styled(
        "Mkt↓  ",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    for (i, r) in ranges.iter().enumerate().take(mid) {
        let label = format_range_label(r);
        let color = range_color(theme, r);
        let pct = percentages[i].percentage;
        let share = match pct {
            Some(v) => format!("{:.1}%", v),
            None => "--".to_string(),
        };
        line1.push(Span::styled(
            format!("{}:{}({}) ", label, r.stock_count, share),
            Style::default().fg(color),
        ));
    }

    let mut line2 = vec![Span::styled(
        "Mkt↑  ",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    for (i, r) in ranges.iter().enumerate().skip(mid) {
        let label = format_range_label(r);
        let color = range_color(theme, r);
        let pct = percentages[i].percentage;
        let share = match pct {
            Some(v) => format!("{:.1}%", v),
            None => "--".to_string(),
        };
        line2.push(Span::styled(
            format!("{}:{}({}) ", label, r.stock_count, share),
            Style::default().fg(color),
        ));
    }

    vec![Line::from(line1), Line::from(line2)]
}

fn range_color(theme: &TuiTheme, range: &crate::RiseFallRange) -> ratatui::style::Color {
    use crate::RiseFallDistributionType;
    match range.range_type {
        RiseFallDistributionType::NegativeInfinity | RiseFallDistributionType::FallLimit => {
            theme.negative
        }
        RiseFallDistributionType::PositiveInfinity | RiseFallDistributionType::RiseLimit => {
            theme.positive
        }
        RiseFallDistributionType::NormalRange => {
            if range.left_border == Some(0) && range.right_border == Some(0) {
                theme.neutral
            } else if range.left_border.is_some_and(|v| v < 0)
                || range.right_border.is_some_and(|v| v < 0)
            {
                theme.negative
            } else if range.left_border.is_some_and(|v| v > 0)
                || range.right_border.is_some_and(|v| v > 0)
            {
                theme.positive
            } else {
                theme.neutral
            }
        }
        RiseFallDistributionType::Unknown => theme.neutral,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, MarketBreadthSnapshot, RiseFallDistributionType, RiseFallRange, Security};

    fn test_theme() -> TuiTheme {
        crate::tui::theme::CLASSIC
    }

    fn sample_snapshot() -> MarketBreadthSnapshot {
        MarketBreadthSnapshot {
            market: Market::Us,
            plate: Some(Security::new(Market::Us, "USAALL")),
            ranges: vec![
                RiseFallRange {
                    range_type: RiseFallDistributionType::NegativeInfinity,
                    left_border: None,
                    right_border: Some(-700),
                    stock_count: 42,
                },
                RiseFallRange {
                    range_type: RiseFallDistributionType::NormalRange,
                    left_border: Some(-700),
                    right_border: Some(-500),
                    stock_count: 86,
                },
                RiseFallRange {
                    range_type: RiseFallDistributionType::NormalRange,
                    left_border: Some(0),
                    right_border: Some(0),
                    stock_count: 100,
                },
                RiseFallRange {
                    range_type: RiseFallDistributionType::NormalRange,
                    left_border: Some(500),
                    right_border: Some(700),
                    stock_count: 55,
                },
                RiseFallRange {
                    range_type: RiseFallDistributionType::PositiveInfinity,
                    left_border: Some(700),
                    right_border: None,
                    stock_count: 20,
                },
            ],
            total_count: 303,
            received_at: std::time::SystemTime::now(),
        }
    }

    #[test]
    fn wide_layout_renders_all_returned_ranges() {
        let snap = sample_snapshot();
        let pcts = calculate_percentages(&snap);
        let theme = test_theme();
        let lines = build_wide_lines(&snap, &pcts, &theme);
        assert_eq!(lines.len(), 3, "wide: 3 rows (Range, Count, Share)");
    }

    #[test]
    fn compact_layout_splits_into_two_lines() {
        let snap = sample_snapshot();
        let pcts = calculate_percentages(&snap);
        let theme = test_theme();
        let lines = build_compact_lines(&snap, &pcts, &theme);
        assert_eq!(lines.len(), 2, "compact: 2 rows (Mkt↓, Mkt↑)");
    }

    #[test]
    fn negative_zero_positive_colors_are_correct() {
        let theme = test_theme();
        let neg = RiseFallRange {
            range_type: RiseFallDistributionType::NegativeInfinity,
            left_border: None,
            right_border: Some(-700),
            stock_count: 1,
        };
        let zero = RiseFallRange {
            range_type: RiseFallDistributionType::NormalRange,
            left_border: Some(0),
            right_border: Some(0),
            stock_count: 1,
        };
        let pos = RiseFallRange {
            range_type: RiseFallDistributionType::PositiveInfinity,
            left_border: Some(700),
            right_border: None,
            stock_count: 1,
        };
        assert_eq!(range_color(&theme, &neg), theme.negative);
        assert_eq!(range_color(&theme, &zero), theme.neutral);
        assert_eq!(range_color(&theme, &pos), theme.positive);
    }

    #[allow(clippy::assertions_on_constants)]
    #[test]
    fn panel_width_thresholds_are_defined() {
        assert!(BREADTH_MIN_WIDTH < BREADTH_COMPACT_WIDTH);
        assert!(BREADTH_MIN_WIDTH >= 60);
    }
}
