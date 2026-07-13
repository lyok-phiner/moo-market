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
use crate::RiseFallDistributionType;

/// Minimum width that preserves the longest current label, a bar cell, and percentage.
pub const BREADTH_MIN_WIDTH: u16 = 18;

/// Preferred width when horizontal space is available.
pub const BREADTH_PREFERRED_WIDTH: u16 = 42;

/// Width threshold for showing the percentage column.
pub const BREADTH_PERCENT_WIDTH: u16 = 18;

const LABEL_WIDTH: usize = 8;
const PERCENT_WIDTH: usize = 7;
const FULL_BLOCK: char = '█';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BreadthIntensity {
    Neutral,
    Level1,
    Level2,
    Level3,
    Level4,
    Unknown,
}

pub(super) fn range_intensity(range: &crate::RiseFallRange) -> BreadthIntensity {
    match range.range_type {
        RiseFallDistributionType::RiseLimit
        | RiseFallDistributionType::FallLimit
        | RiseFallDistributionType::PositiveInfinity
        | RiseFallDistributionType::NegativeInfinity => BreadthIntensity::Level4,
        RiseFallDistributionType::Unknown => BreadthIntensity::Unknown,
        RiseFallDistributionType::NormalRange
            if range.left_border == Some(0) && range.right_border == Some(0) =>
        {
            BreadthIntensity::Neutral
        }
        RiseFallDistributionType::NormalRange => {
            let magnitude = range
                .left_border
                .into_iter()
                .chain(range.right_border)
                .map(i32::unsigned_abs)
                .max()
                .unwrap_or(0);
            match magnitude {
                0..=3 => BreadthIntensity::Level1,
                4..=5 => BreadthIntensity::Level2,
                6..=7 => BreadthIntensity::Level3,
                _ => BreadthIntensity::Level4,
            }
        }
    }
}

pub(super) fn range_style(theme: &TuiTheme, range: &crate::RiseFallRange) -> Style {
    let color = match range.range_type {
        RiseFallDistributionType::RiseLimit | RiseFallDistributionType::PositiveInfinity => {
            theme.positive
        }
        RiseFallDistributionType::FallLimit | RiseFallDistributionType::NegativeInfinity => {
            theme.negative
        }
        RiseFallDistributionType::NormalRange
            if range.left_border.is_some_and(|value| value > 0)
                || range.right_border.is_some_and(|value| value > 0) =>
        {
            theme.positive
        }
        RiseFallDistributionType::NormalRange
            if range.left_border.is_some_and(|value| value < 0)
                || range.right_border.is_some_and(|value| value < 0) =>
        {
            theme.negative
        }
        RiseFallDistributionType::NormalRange | RiseFallDistributionType::Unknown => theme.neutral,
    };
    let modifier = match range_intensity(range) {
        BreadthIntensity::Neutral | BreadthIntensity::Level1 => Modifier::DIM,
        BreadthIntensity::Level2 => Modifier::empty(),
        BreadthIntensity::Level3 => Modifier::BOLD,
        BreadthIntensity::Level4 => Modifier::BOLD | Modifier::UNDERLINED,
        BreadthIntensity::Unknown => Modifier::DIM | Modifier::ITALIC,
    };
    Style::default().fg(color).add_modifier(modifier)
}

/// Compute the total rendered eighth-cells on the shared total-market scale.
pub(super) fn breadth_bar_eighths(count: u64, total: u64, bar_width: usize) -> usize {
    if count == 0 || total == 0 || bar_width == 0 {
        return 0;
    }
    let maximum = bar_width.saturating_mul(8);
    let calculated = (count as u128)
        .saturating_mul(maximum as u128)
        .checked_div(total as u128)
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

pub(super) fn breadth_bar(count: u64, total: u64, bar_width: usize) -> String {
    let eighths = breadth_bar_eighths(count, total, bar_width);
    let full_cells = eighths / 8;
    let remainder = eighths % 8;
    let mut bar = FULL_BLOCK.to_string().repeat(full_cells);
    if let Some(partial) = eighth_char(remainder) {
        bar.push(partial);
    }
    bar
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
        .saturating_sub(percent_width);

    let mut ordered: Vec<_> = snapshot.ranges.iter().enumerate().collect();
    ordered.sort_by_key(|(_, range)| semantic_order_key(range));

    ordered
        .into_iter()
        .map(|(source_index, r)| {
            let label = format_range_label(r);
            let style = range_style(theme, r);
            let bar = breadth_bar(r.stock_count, total, bar_width);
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
                Span::styled(format!("{label:<LABEL_WIDTH$}"), style),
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
