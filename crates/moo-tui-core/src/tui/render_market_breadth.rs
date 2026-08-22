use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::tui::market_breadth::{
    calculate_percentages, format_title, MarketBreadthState, MarketBreadthWorkflow,
};
use crate::tui::theme::TuiTheme;
use crate::tui::theme::{BorderRole, StatusRole, TextRole};
use moo::RiseFallDistributionType;

/// Minimum width that preserves the longest current label, a bar cell, and percentage.
pub const BREADTH_MIN_WIDTH: u16 = 18;

/// Preferred width when horizontal space is available.
/// LCOL-001: no longer drives the watchlist column width (stack uses
/// its own 30-col width); retained for potential future tuning.
#[allow(dead_code)]
pub const BREADTH_PREFERRED_WIDTH: u16 = 25;

/// Width threshold for showing the percentage column.
pub const BREADTH_PERCENT_WIDTH: u16 = 18;

const PERCENT_WIDTH: usize = 7;
const FULL_BLOCK: char = '█';

pub const BREADTH_COLOR_SCALE_LIMIT_PERCENT: f64 = 10.0;

/// Directional buckets at or beyond +/-7% are visually emphasized as extremes.
/// The rule is presentation-only and uses existing range boundaries; it does not
/// inspect daemon state, subscriptions, or strategy signals.
pub const BREADTH_EXTREME_MAGNITUDE_PERCENT: f64 = 7.0;

pub(super) fn range_signed_magnitude(range: &moo::RiseFallRange) -> Option<f64> {
    match range.range_type {
        RiseFallDistributionType::RiseLimit => Some(BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        RiseFallDistributionType::FallLimit => Some(-BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        RiseFallDistributionType::PositiveInfinity => Some(BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        RiseFallDistributionType::NegativeInfinity => Some(-BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        RiseFallDistributionType::Unknown => None,
        RiseFallDistributionType::NormalRange => {
            let left = range.left_border? as f64;
            let right = range.right_border? as f64;
            Some(if left == 0.0 && right == 0.0 {
                0.0
            } else if left >= 0.0 && right >= 0.0 {
                left.max(right)
            } else if left <= 0.0 && right <= 0.0 {
                left.min(right)
            } else {
                (left + right) / 2.0
            })
        }
    }
}

pub(super) fn range_style(theme: &TuiTheme, range: &moo::RiseFallRange) -> Style {
    theme.breadth_style(range_signed_magnitude(range))
}

pub(super) fn is_extreme_directional_range(range: &moo::RiseFallRange) -> bool {
    range_signed_magnitude(range)
        .is_some_and(|value| value.is_finite() && value.abs() >= BREADTH_EXTREME_MAGNITUDE_PERCENT)
}

pub(super) fn range_presentation_style(theme: &TuiTheme, range: &moo::RiseFallRange) -> Style {
    let style = range_style(theme, range);
    if is_extreme_directional_range(range) {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    }
}

/// Compute the total rendered eighth-cells on the shared total-market scale.
pub(super) fn breadth_bar_eighths(count: u64, maximum_count: u64, bar_width: usize) -> usize {
    if count == 0 || maximum_count == 0 || bar_width == 0 {
        return 0;
    }
    let maximum = bar_width.saturating_mul(8);
    let calculated = (count as u128)
        .saturating_mul(maximum as u128)
        .checked_div(maximum_count as u128)
        .unwrap_or(0)
        .min(maximum as u128) as usize;
    calculated.max(1)
}

pub(super) fn eighth_char(remainder: usize) -> Option<char> {
    match remainder {
        1 => Some('▏'),
        2 => Some('▎'),
        3 => Some('▍'),
        4 => Some('▌'),
        5 => Some('▋'),
        6 => Some('▊'),
        7 => Some('▉'),
        _ => None,
    }
}

pub(super) fn breadth_bar(count: u64, maximum_count: u64, bar_width: usize) -> String {
    let eighths = breadth_bar_eighths(count, maximum_count, bar_width);
    let full_cells = eighths / 8;
    let remainder = eighths % 8;
    let mut bar = FULL_BLOCK.to_string().repeat(full_cells);
    if let Some(partial) = eighth_char(remainder) {
        bar.push(partial);
    }
    bar
}

fn semantic_order_key(
    range: &moo::RiseFallRange,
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
    snapshot: &'a moo::MarketBreadthSnapshot,
    percentages: &'a [crate::tui::market_breadth::RangePercentage],
    theme: &'a TuiTheme,
    area_width: u16,
) -> Vec<Line<'a>> {
    let inner_width = area_width.saturating_sub(2) as usize;
    let show_percent = area_width >= BREADTH_PERCENT_WIDTH;
    let percent_width = if show_percent { PERCENT_WIDTH } else { 0 };
    let bar_width = inner_width.saturating_sub(percent_width);
    let maximum_count = snapshot
        .ranges
        .iter()
        .map(|range| range.stock_count)
        .max()
        .unwrap_or(0);

    let mut ordered: Vec<_> = snapshot.ranges.iter().enumerate().collect();
    ordered.sort_by_key(|(_, range)| semantic_order_key(range));

    ordered
        .into_iter()
        .map(|(source_index, r)| {
            let style = range_presentation_style(theme, r);
            let bar = breadth_bar(r.stock_count, maximum_count, bar_width);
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
                Span::styled(format!("{bar:<bar_width$}"), style),
                Span::styled(pct_text, style),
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
                .title(Line::from(title).style(theme.text_style(TextRole::Title)))
                .borders(Borders::ALL)
                .border_style(theme.border_style(BorderRole::Normal));
            let inner = block.inner(area);
            frame.render_widget(block, area);
            let text = Paragraph::new("Loading...").style(theme.status_style(StatusRole::Pending));
            frame.render_widget(text, inner);
            true
        }
        MarketBreadthState::Ready(snapshot) | MarketBreadthState::Stale { last: snapshot, .. } => {
            let border_style = if workflow.state.is_stale() {
                theme.status_style(StatusRole::Warning)
            } else {
                theme.border_style(BorderRole::Normal)
            };
            let percentages = calculate_percentages(snapshot);
            let lines = build_breadth_lines(snapshot, &percentages, theme, area.width);
            let paragraph = Paragraph::new(ratatui::text::Text::from(lines)).block(
                Block::default()
                    .title(Line::from(title.to_string()).style(theme.text_style(TextRole::Title)))
                    .borders(Borders::ALL)
                    .border_style(border_style),
            );
            frame.render_widget(paragraph, area);
            true
        }
        MarketBreadthState::Error(msg) => {
            let block = Block::default()
                .title(Line::from(title).style(theme.text_style(TextRole::Title)))
                .borders(Borders::ALL)
                .border_style(theme.status_style(StatusRole::Error));
            let inner = block.inner(area);
            frame.render_widget(block, area);
            let text = Paragraph::new(format!("Error: {msg}"))
                .style(theme.status_style(StatusRole::Error));
            frame.render_widget(text, inner);
            true
        }
    }
}
