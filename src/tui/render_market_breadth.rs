use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::tui::market_breadth::{
    calculate_percentages, format_range_label, format_title, MarketBreadthState,
    MarketBreadthWorkflow,
};
use crate::tui::theme::TuiTheme;
use crate::RiseFallDistributionType;

/// Minimum width that preserves the longest current label, a bar cell, and count.
pub const BREADTH_MIN_WIDTH: u16 = 30;

/// Preferred width when horizontal space is available.
pub const BREADTH_PREFERRED_WIDTH: u16 = 42;

/// Width threshold for showing the optional percentage column.
pub const BREADTH_PERCENT_WIDTH: u16 = 38;

const LABEL_WIDTH: usize = 8;
const COUNT_WIDTH: usize = 5;
const PERCENT_WIDTH: usize = 7;
pub(super) const BAR_CHAR: &str = "█";

pub(super) fn range_color(theme: &TuiTheme, range: &crate::RiseFallRange) -> ratatui::style::Color {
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

/// Compute bar length for a bucket given total population and available width.
pub(super) fn bar_length(count: u64, total: u64, available_width: usize) -> usize {
    if total == 0 || available_width == 0 {
        return 0;
    }
    count
        .saturating_mul(available_width as u64)
        .checked_div(total)
        .unwrap_or(0)
        .min(available_width as u64) as usize
}

fn semantic_order_key(
    range: &crate::RiseFallRange,
) -> (u8, std::cmp::Reverse<i32>, std::cmp::Reverse<i32>) {
    use std::cmp::Reverse;

    let left = range.left_border.unwrap_or(i32::MIN);
    let right = range.right_border.unwrap_or(i32::MAX);
    let group = match range.range_type {
        RiseFallDistributionType::RiseLimit => 0,
        RiseFallDistributionType::PositiveInfinity => 1,
        RiseFallDistributionType::NormalRange
            if range.left_border == Some(0) && range.right_border == Some(0) =>
        {
            3
        }
        RiseFallDistributionType::NormalRange
            if range.left_border.is_some_and(|value| value > 0)
                || range.right_border.is_some_and(|value| value > 0) =>
        {
            2
        }
        RiseFallDistributionType::NormalRange => 4,
        RiseFallDistributionType::NegativeInfinity => 5,
        RiseFallDistributionType::FallLimit => 6,
        RiseFallDistributionType::Unknown => 7,
    };
    (group, Reverse(left), Reverse(right))
}

/// Build vertical rows for breadth buckets.
pub(super) fn build_breadth_lines<'a>(
    snapshot: &'a crate::MarketBreadthSnapshot,
    percentages: &'a [crate::tui::market_breadth::RangePercentage],
    theme: &'a TuiTheme,
    area_width: u16,
) -> Vec<Line<'a>> {
    let total = snapshot.total_count;
    let inner_width = area_width.saturating_sub(2) as usize;
    let show_percent = area_width >= BREADTH_PERCENT_WIDTH;
    let percent_width = if show_percent { PERCENT_WIDTH } else { 0 };
    let bar_width = inner_width
        .saturating_sub(LABEL_WIDTH)
        .saturating_sub(COUNT_WIDTH)
        .saturating_sub(percent_width);

    let mut ordered: Vec<_> = snapshot.ranges.iter().enumerate().collect();
    ordered.sort_by_key(|(_, range)| semantic_order_key(range));

    ordered
        .into_iter()
        .map(|(source_index, r)| {
            let label = format_range_label(r);
            let color = range_color(theme, r);
            let count = r.stock_count;
            let blen = bar_length(count, total, bar_width);
            let bar = BAR_CHAR.repeat(blen);
            let pct_text = if show_percent {
                match percentages
                    .get(source_index)
                    .and_then(|percentage| percentage.percentage)
                {
                    Some(v) => format!(" {:5.1}%", v),
                    None => "     --".to_string(),
                }
            } else {
                String::new()
            };

            Line::from(vec![
                Span::styled(format!("{label:<LABEL_WIDTH$}"), Style::default().fg(color)),
                Span::styled(format!("{bar:<bar_width$}"), Style::default().fg(color)),
                Span::styled(format!(" {count:>4}"), Style::default().fg(color)),
                Span::styled(pct_text, Style::default().fg(color)),
            ])
        })
        .collect()
}

/// Render the market breadth panel as vertical rows with horizontal bars.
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

    match &workflow.state {
        MarketBreadthState::Loading => {
            let block = Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(theme.border_style());
            let inner = block.inner(area);
            frame.render_widget(block, area);
            let text = Paragraph::new("Loading...").style(theme.pending_style());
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
            let lines = build_breadth_lines(snapshot, &percentages, theme, area.width);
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
            let text = Paragraph::new(format!("Error: {msg}")).style(theme.error_style());
            frame.render_widget(text, inner);
            true
        }
    }
}
