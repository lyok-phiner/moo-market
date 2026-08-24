//! Pure responsive dashboard layout policy.
//!
//! This module maps the terminal rectangle to panel rectangles only. It owns no
//! application state, IPC, worker lifecycle, or renderer I/O.

use ratatui::layout::Rect;

// LCOL-001 — stacked left column: Watchlist → Market Breadth → Benchmark share
// one column; the Candle/RS chart area takes the remaining width.

/// Compact deterministic height of the Market Breadth panel inside the stack.
pub(crate) const MARKET_BREADTH_COMPACT_HEIGHT: u16 = 11;

/// Shared outer width of the stacked column (matches the legacy watchlist
/// column width so dense rows gain vertical density without narrowing charts
/// below their usable size).
pub(crate) const STACK_COLUMN_WIDTH: u16 = 31;

/// Minimum width left for the Candle/RS chart area next to the stack.
const CHARTS_MIN_WIDTH: u16 = 12;

/// Horizontal split: stacked Watchlist/Breadth/Benchmark column on the left,
/// chart area on the right. On very narrow terminals the stack shrinks first
/// and the chart area keeps at least `CHARTS_MIN_WIDTH`.
pub(crate) fn stack_split(area: Rect) -> (Rect, Rect) {
    let stack_w = STACK_COLUMN_WIDTH.min(area.width.saturating_sub(CHARTS_MIN_WIDTH));
    let stack = Rect {
        x: area.x,
        y: area.y,
        width: stack_w,
        height: area.height,
    };
    let charts = Rect {
        x: area.x + stack_w,
        y: area.y,
        width: area.width.saturating_sub(stack_w),
        height: area.height,
    };
    (stack, charts)
}

/// Vertical split of the stack column, fixed order top→bottom:
/// Watchlist (flexible remainder) → Market Breadth (compact) → Benchmark
/// (compact). Never panics or underflows; on tiny heights the flexible
/// Watchlist collapses first while order and non-overlap are preserved.
/// LCOL-002 — maximum visible Watchlist symbol rows.
pub(crate) const WATCHLIST_MAX_VISIBLE_ROWS: usize = 10;

/// R3MCOL-002 — Watchlist panel overhead above its symbol rows:
/// top border (1) + bottom border (1) = 2 rows. The former group-name row was
/// removed in R3MCOL-002.
pub(crate) const WATCHLIST_OVERHEAD_ROWS: u16 = 2;

/// Result of the stacked-column vertical split (LCOL-003): Watchlist → ETF
/// Benchmark (fills remainder) → Market Breadth (bottom). Heights always sum
/// to the stack height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StackPanels {
    pub watchlist: Rect,
    pub benchmark: Rect,
    pub breadth: Rect,
}

/// Vertical split of the stack column, fixed order top→bottom:
/// Watchlist (content-sized, capped at `WATCHLIST_MAX_VISIBLE_ROWS` visible
/// symbol rows) → Market Breadth (compact) → Benchmark (compact).
///
/// Deterministic degradation on tiny stacks: the effective visible Watchlist
/// rows shrink first (never below zero), order and non-overlap are preserved,
pub(crate) fn stack_panels(
    stack: Rect,
    watchlist_symbol_count: usize,
    breadth_height: u16,
) -> StackPanels {
    // 1) Watchlist: content-derived, capped at 10 visible dense rows.
    let visible_rows = (watchlist_symbol_count.min(WATCHLIST_MAX_VISIBLE_ROWS)) as u16;
    let watchlist_h = WATCHLIST_OVERHEAD_ROWS
        .saturating_add(visible_rows)
        .min(stack.height);

    // 2) Market Breadth: fixed compact height, clamped to what remains.
    let breadth_h = breadth_height.min(stack.height.saturating_sub(watchlist_h));

    // 3) Benchmark: every remaining row between Watchlist and Breadth.
    let benchmark_h = stack
        .height
        .saturating_sub(watchlist_h)
        .saturating_sub(breadth_h);

    let row = |y: u16, h: u16| Rect {
        x: stack.x,
        y,
        width: stack.width,
        height: h,
    };
    StackPanels {
        watchlist: row(stack.y, watchlist_h),
        benchmark: row(stack.y + watchlist_h, benchmark_h),
        breadth: row(stack.y + watchlist_h + benchmark_h, breadth_h),
    }
}

#[cfg(test)]
mod lcol002_tests {
    use super::*;

    fn rects(count: usize, stack_h: u16) -> StackPanels {
        stack_panels(
            Rect::new(0, 0, 30, stack_h),
            count,
            MARKET_BREADTH_COMPACT_HEIGHT,
        )
    }

    /// LCOL-003 — order is Watchlist → Benchmark → Breadth (bottom).
    #[test]
    fn lcol003_order_watchlist_benchmark_breadth() {
        let p = rects(5, 40);
        assert!(p.watchlist.y < p.benchmark.y);
        assert!(p.benchmark.y < p.breadth.y);
        assert_eq!(p.breadth.height, MARKET_BREADTH_COMPACT_HEIGHT);
    }

    #[test]
    fn lcol002_heights_for_0_1_5_10_symbols() {
        // R3MCOL-002 overhead: borders only (2 rows) + symbol rows.
        assert_eq!(rects(0, 40).watchlist.height, 2);
        assert_eq!(rects(1, 40).watchlist.height, 3);
        assert_eq!(rects(5, 40).watchlist.height, 7);
        assert_eq!(rects(10, 40).watchlist.height, 12);
    }

    #[test]
    fn lcol002_eleven_and_more_capped_at_ten() {
        let ten = rects(10, 60);
        for count in [11usize, 50, 100] {
            assert_eq!(rects(count, 60).watchlist.height, ten.watchlist.height);
        }
    }

    #[test]
    fn lcol003_column_fully_consumed_no_trailing_space() {
        // LCOL-003 hard criterion: heights always sum to the stack height —
        // no trailing filler exists in any normal layout.
        for (count, h) in [
            (0usize, 40),
            (1, 40),
            (3, 40),
            (5, 40),
            (10, 40),
            (50, 40),
            (5, 24),
            (0, 24),
            (2, 20),
            (1, 16),
        ] {
            let p = rects(count, h);
            assert_eq!(
                p.watchlist.height + p.benchmark.height + p.breadth.height,
                h,
                "count={count} h={h}"
            );
        }
    }

    #[test]
    fn lcol003_benchmark_absorbs_terminal_growth() {
        // Same symbols, same breadth height; taller stack ⇒ benchmark grows.
        let short = rects(5, 30);
        let tall = rects(5, 40);
        assert_eq!(
            tall.benchmark.height - short.benchmark.height,
            10,
            "benchmark absorbs all terminal growth"
        );
        assert_eq!(short.breadth.height, tall.breadth.height);
        assert_eq!(short.watchlist.height, tall.watchlist.height);
    }

    #[test]
    fn lcol003_watchlist_growth_steals_only_from_benchmark() {
        let small = rects(3, 40);
        let big = rects(10, 40);
        assert_eq!(
            big.watchlist.height - small.watchlist.height,
            7,
            "watchlist grows by the extra symbol rows"
        );
        assert_eq!(
            small.benchmark.height - big.benchmark.height,
            7,
            "benchmark shrinks by exactly that amount"
        );
        assert_eq!(small.breadth.height, big.breadth.height);
        // Column remains fully consumed.
        assert_eq!(
            small.watchlist.height + small.benchmark.height + small.breadth.height,
            big.watchlist.height + big.benchmark.height + big.breadth.height
        );
    }

    #[test]
    fn lcol002_same_column_x_and_width() {
        let p = rects(4, 40);
        assert_eq!(p.watchlist.x, p.benchmark.x);
        assert_eq!(p.benchmark.x, p.breadth.x);
        assert_eq!(p.watchlist.width, p.breadth.width);
        assert_eq!(p.breadth.width, p.benchmark.width);
    }
}
