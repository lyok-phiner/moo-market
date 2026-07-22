//! Pure responsive dashboard layout policy.
//!
//! This module maps the terminal rectangle to panel rectangles only. It owns no
//! application state, IPC, worker lifecycle, or renderer I/O.

use ratatui::layout::{Constraint, Direction, Layout, Rect};

use super::render_market_breadth;
#[cfg(test)]
use super::render_rs_windows::watchlist_rs_columns;

// Watchlist scan hierarchy reserves compact fixed widths for market movement
// before granting the flexible remainder to the symbol identity column.
pub(super) const LAST_WIDTH: usize = 9;
pub(super) const CHANGE_RATE_WIDTH: usize = 9;
pub(super) const SYMBOL_MIN_WIDTH: u16 = 16;
pub(super) const RS_COLUMN_WIDTH: u16 = 7;
pub(super) const RS_BENCHMARK_WIDTH: u16 = 7;
pub(super) const RS_SHOW_CURRENT_MIN_WIDTH: u16 = required_watchlist_width(1);
pub(super) const RS_SHOW_CURRENT_1M_MIN_WIDTH: u16 = required_watchlist_width(2);
pub(super) const RS_SHOW_THROUGH_5M_MIN_WIDTH: u16 = required_watchlist_width(3);
pub(super) const RS_SHOW_THROUGH_15M_MIN_WIDTH: u16 = required_watchlist_width(4);
pub(super) const RS_SHOW_THROUGH_30M_MIN_WIDTH: u16 = required_watchlist_width(5);
pub(super) const RS_SHOW_ALL_MIN_WIDTH: u16 = required_watchlist_width(6);
const TABLE_BORDER_WIDTH: u16 = 2;
const TABLE_COLUMN_SPACING: u16 = 1;
const TOP30_MIN_WIDTH: u16 = 55;
const MARKET_BREADTH_STACK_HEIGHT: u16 = 11;
const INDUSTRY_PANEL_MIN_HEIGHT: u16 = 3;

const fn required_watchlist_width(rs_column_count: u16) -> u16 {
    let fixed_widths = SELECTION_MARKER_WIDTH as u16
        + SYMBOL_MIN_WIDTH
        + LAST_WIDTH as u16
        + CHANGE_RATE_WIDTH as u16
        + RS_BENCHMARK_WIDTH;
    let column_count = 5 + rs_column_count;
    TABLE_BORDER_WIDTH
        + fixed_widths
        + rs_column_count * RS_COLUMN_WIDTH
        + (column_count - 1) * TABLE_COLUMN_SPACING
}

use super::render_helpers::SELECTION_MARKER_WIDTH;

pub(super) fn left_panel_rects(area: Rect) -> (Rect, Option<Rect>) {
    if area.height < MARKET_BREADTH_STACK_HEIGHT + INDUSTRY_PANEL_MIN_HEIGHT {
        return (area, None);
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(MARKET_BREADTH_STACK_HEIGHT),
            Constraint::Min(INDUSTRY_PANEL_MIN_HEIGHT),
        ])
        .split(area);
    (chunks[0], Some(chunks[1]))
}

pub(super) fn main_panel_rects(area: Rect) -> (Option<Rect>, Rect, Rect) {
    const WATCHLIST_BASE_MIN_WIDTH: u16 = 40;
    const HORIZONTAL_MAIN_MIN_WIDTH: u16 = TOP30_MIN_WIDTH + WATCHLIST_BASE_MIN_WIDTH;

    let breadth_width = area
        .width
        .saturating_sub(HORIZONTAL_MAIN_MIN_WIDTH)
        .min(render_market_breadth::BREADTH_PREFERRED_WIDTH);
    let show_breadth = breadth_width >= render_market_breadth::BREADTH_MIN_WIDTH;

    if show_breadth {
        let remaining = area.width.saturating_sub(breadth_width);
        let watchlist_width = remaining
            .saturating_sub(TOP30_MIN_WIDTH)
            .clamp(WATCHLIST_BASE_MIN_WIDTH, RS_SHOW_ALL_MIN_WIDTH);
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(breadth_width),
                Constraint::Min(TOP30_MIN_WIDTH),
                Constraint::Length(watchlist_width),
            ])
            .split(area);
        (Some(chunks[0]), chunks[1], chunks[2])
    } else if area.width >= HORIZONTAL_MAIN_MIN_WIDTH {
        let watchlist_width = area
            .width
            .saturating_sub(TOP30_MIN_WIDTH)
            .clamp(WATCHLIST_BASE_MIN_WIDTH, RS_SHOW_ALL_MIN_WIDTH);
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(TOP30_MIN_WIDTH),
                Constraint::Length(watchlist_width),
            ])
            .split(area);
        (None, chunks[0], chunks[1])
    } else {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
            .split(area);
        (None, chunks[0], chunks[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_layout_puts_breadth_left_top30_middle_watchlist_right() {
        let area = Rect::new(0, 0, 200, 30);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        let breadth = breadth.unwrap();
        assert_eq!(breadth.x, 0);
        assert_eq!(
            breadth.width,
            render_market_breadth::BREADTH_PREFERRED_WIDTH
        );
        assert_eq!(rank.x, breadth.width);
        assert_eq!(watchlist.x, rank.x + rank.width);
        assert_eq!(watchlist.width, RS_SHOW_ALL_MIN_WIDTH);
        assert_eq!(breadth.width + rank.width + watchlist.width, area.width);
        assert_eq!(watchlist_rs_columns(watchlist.width).len(), 6);
    }

    #[test]
    fn constrained_three_column_layout_shrinks_breadth_before_hiding_it() {
        let area = Rect::new(0, 0, 125, 30);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        let breadth = breadth.expect("breadth remains visible at its minimum width");
        assert_eq!(breadth.width, 30);
        assert_eq!(rank.width, TOP30_MIN_WIDTH);
        assert_eq!(watchlist.width, 40);
        assert_eq!(watchlist.x, rank.x + rank.width);
    }

    #[test]
    fn narrow_layout_hides_only_breadth_and_preserves_top30() {
        let area = Rect::new(0, 0, 100, 30);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        assert!(breadth.is_none(), "breadth should not show at width 100");
        assert_eq!(rank.width + watchlist.width, area.width);
        assert!(rank.width >= TOP30_MIN_WIDTH);
        assert!(watchlist.width >= 40);
    }

    #[test]
    fn tiny_layout_stacks_top30_and_watchlist_without_panicking() {
        let area = Rect::new(0, 0, 20, 5);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        assert!(breadth.is_none());
        assert_eq!(rank.width, area.width);
        assert_eq!(watchlist.width, area.width);
        assert_eq!(rank.height + watchlist.height, area.height);
    }

    #[test]
    fn left_panels_are_adjacent_and_disjoint_at_normal_height() {
        let area = Rect::new(0, 3, 42, 40);
        let (breadth, industry) = left_panel_rects(area);
        let industry = industry.expect("industry panel visible");
        assert_eq!(breadth.x, industry.x);
        assert_eq!(breadth.width, industry.width);
        assert_eq!(breadth.y + breadth.height, industry.y);
        assert_eq!(breadth.height, MARKET_BREADTH_STACK_HEIGHT);
        assert_eq!(industry.y + industry.height, area.y + area.height);
    }

    #[test]
    fn industry_collapses_before_breadth_at_short_heights() {
        for height in 0..(MARKET_BREADTH_STACK_HEIGHT + INDUSTRY_PANEL_MIN_HEIGHT) {
            let area = Rect::new(0, 0, 42, height);
            let (breadth, industry) = left_panel_rects(area);
            assert_eq!(breadth, area);
            assert!(industry.is_none());
        }
    }

    #[test]
    fn minimum_both_panel_height_preserves_breadth_rows_and_borders() {
        let height = MARKET_BREADTH_STACK_HEIGHT + INDUSTRY_PANEL_MIN_HEIGHT;
        let area = Rect::new(0, 0, 42, height);
        let (breadth, industry) = left_panel_rects(area);
        assert_eq!(breadth.height, MARKET_BREADTH_STACK_HEIGHT);
        assert_eq!(industry.unwrap().height, INDUSTRY_PANEL_MIN_HEIGHT);
    }
}
