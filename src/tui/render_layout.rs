//! Pure responsive dashboard layout policy.
//!
//! This module maps the terminal rectangle to panel rectangles only. It owns no
//! application state, IPC, worker lifecycle, or renderer I/O.

use ratatui::layout::{Constraint, Direction, Layout, Rect};

use super::render_market_breadth;

// Watchlist scan hierarchy reserves compact fixed widths for market movement
// before granting the flexible remainder to the symbol identity column.
#[allow(dead_code)]
pub(super) const LAST_WIDTH: usize = 9;
#[allow(dead_code)]
pub(super) const CHANGE_RATE_WIDTH: usize = 9;
#[allow(dead_code)]
pub(super) const SYMBOL_MIN_WIDTH: u16 = 30;
const MARKET_BREADTH_STACK_HEIGHT: u16 = 11;
const INDUSTRY_PANEL_MIN_HEIGHT: u16 = 3;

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

pub(super) fn main_panel_rects(area: Rect) -> (Option<Rect>, Rect) {
    const WATCHLIST_BASE_MIN_WIDTH: u16 = 40;

    let breadth_width = area
        .width
        .saturating_sub(WATCHLIST_BASE_MIN_WIDTH)
        .min(render_market_breadth::BREADTH_PREFERRED_WIDTH);
    let show_breadth = breadth_width >= render_market_breadth::BREADTH_MIN_WIDTH;

    if show_breadth {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(breadth_width),
                Constraint::Min(WATCHLIST_BASE_MIN_WIDTH),
            ])
            .split(area);
        (Some(chunks[0]), chunks[1])
    } else {
        (None, area)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_layout_puts_breadth_left_and_watchlist_right() {
        let area = Rect::new(0, 0, 200, 30);
        let (breadth, watchlist) = main_panel_rects(area);
        let breadth = breadth.unwrap();
        assert_eq!(breadth.x, 0);
        assert_eq!(
            breadth.width,
            render_market_breadth::BREADTH_PREFERRED_WIDTH
        );
        assert_eq!(watchlist.x, breadth.x + breadth.width);
        assert!(watchlist.width >= 40);
        assert_eq!(breadth.width + watchlist.width, area.width);
    }

    #[test]
    fn constrained_two_column_layout_shrinks_breadth_before_hiding_it() {
        let area = Rect::new(0, 0, 80, 30);
        let (breadth, watchlist) = main_panel_rects(area);
        let breadth = breadth.expect("breadth remains visible");
        assert!(breadth.width >= render_market_breadth::BREADTH_MIN_WIDTH);
        assert_eq!(watchlist.x, breadth.x + breadth.width);
        assert!(watchlist.width >= 40);
        assert!(breadth.width + watchlist.width <= area.width);
    }

    #[test]
    fn narrow_layout_hides_breadth_when_insufficient_width() {
        let area = Rect::new(0, 0, 50, 30);
        let (breadth, watchlist) = main_panel_rects(area);
        assert!(breadth.is_none(), "breadth should not show at width 50");
        assert_eq!(watchlist.width, area.width);
    }

    #[test]
    fn any_width_assigns_full_area_to_watchlist_when_breadth_hidden() {
        let area = Rect::new(0, 0, 20, 5);
        let (breadth, watchlist) = main_panel_rects(area);
        assert!(breadth.is_none());
        assert_eq!(watchlist, area);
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
