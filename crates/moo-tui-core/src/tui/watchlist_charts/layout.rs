//! Pure geometry contract for the top-4 watchlist chart panel.
//!
//! Splits an inner area (watchlist body, excluding borders/titles) into 4 equal
//! symbol rows. Each row is further split into Info / Intraday Chart / RS Chart
//! columns at a strict 50/50 division of the post-info width (P197: RS and
//! Candle/K-line swapped so Candle sits beside Info and RS is rightmost).
//!
//! # Single Chart Infrastructure
//!
//! This module produces Rects only. It does NOT:
//! - hold or reference any data
//! - call any renderer
//! - depend on App, IPC, or daemon state
//!
//! Output is consumed by the panel composer (Phase RS-TUI-004 onward) which maps
//! data into each rect.

use ratatui::layout::Rect;

// ──────────────────────────────────────────────
// Constants
// ──────────────────────────────────────────────

/// Minimum content width for the Info column (Symbol / Last / Change%).
pub const INFO_COLUMN_MIN_WIDTH: u16 = 22;
/// Maximum content width for the Info column.
pub const INFO_COLUMN_MAX_WIDTH: u16 = 30;
/// Separator width between Info / RS / Intraday (1 column each).
pub const SEPARATOR_WIDTH: u16 = 1;

// ──────────────────────────────────────────────
// Responsive thresholds
// ──────────────────────────────────────────────

/// Minimum row inner width for Full mode (Info + 2 charts with labels).
pub const FULL_MODE_MIN_WIDTH: u16 = 90;
/// Minimum row inner width for Compact mode.
pub const COMPACT_MODE_MIN_WIDTH: u16 = 65;

// ──────────────────────────────────────────────
// Output types
// ──────────────────────────────────────────────

/// Layout result for one symbol row.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RowRects {
    /// Rect for the Info column (Symbol / Last / Change%).
    pub info: Rect,
    /// Rect for the RS trend chart.
    pub rs_chart: Rect,
    /// Rect for the intraday price chart.
    pub intraday_chart: Rect,
}

/// Height reserved for the panel header (group tabs / title line).
pub const HEADER_HEIGHT: u16 = 3;

/// Complete layout result for the 4-row chart panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartPanelLayout {
    /// Rect for the header row (group tabs / title).
    pub header: Rect,
    /// Rect for each of the 4 symbol rows, top to bottom.
    pub rows: [RowRects; 4],
}

// ──────────────────────────────────────────────
// Responsive mode
// ──────────────────────────────────────────────

/// Width-responsive display mode for a single row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowDisplayMode {
    /// Full: Info + labeled charts + tick marks.
    Full,
    /// Compact: abbreviated labels, fewer decorations.
    Compact,
    /// Narrow: sparkline-only charts, no labels.
    Narrow,
}

impl RowDisplayMode {
    /// Determine the display mode from the row's inner width.
    ///
    /// `row_inner_width` is the full row width (before Info/chart split).
    pub fn from_width(row_inner_width: u16) -> Self {
        if row_inner_width >= FULL_MODE_MIN_WIDTH {
            Self::Full
        } else if row_inner_width >= COMPACT_MODE_MIN_WIDTH {
            Self::Compact
        } else {
            Self::Narrow
        }
    }
}

// ──────────────────────────────────────────────
// Core layout functions
// ──────────────────────────────────────────────

/// Compute the 4 row rects that exactly fill `inner_area` height.
///
/// The remainder `inner_height % 4` is distributed one extra pixel per row
/// from top to bottom, guaranteeing:
/// - total height == inner_area.height
/// - no gaps
/// - no overlap
/// - deterministic at every terminal size
fn split_rows(inner_area: Rect) -> [Rect; 4] {
    let base = inner_area.height / 4;
    let remainder = inner_area.height % 4;

    let mut rows = [Rect::default(); 4];
    let mut y = inner_area.y;

    for (i, row) in rows.iter_mut().enumerate() {
        let h = base + if (i as u16) < remainder { 1 } else { 0 };
        *row = Rect {
            x: inner_area.x,
            y,
            width: inner_area.width,
            height: h,
        };
        y += h;
    }

    rows
}

/// Compute the Info / Intraday / RS column rects within a single row.
///
/// Width allocation:
/// - Info column: clamped to `[INFO_COLUMN_MIN_WIDTH, INFO_COLUMN_MAX_WIDTH]`
/// - Remaining combined chart width after Info + 2 separators is split
///   2:1 between the Intraday (Candle) chart and the RS chart (P198), with
///   Candle placed beside Info and RS rightmost (P197); the odd remainder
///   (if any) is folded into the Candle side.
fn split_row_columns(row: Rect, info_width: u16) -> RowRects {
    let info_w = info_width.clamp(INFO_COLUMN_MIN_WIDTH, INFO_COLUMN_MAX_WIDTH);
    let sep_total = SEPARATOR_WIDTH * 2; // one between Info/Intraday, one between Intraday/RS

    let chart_total = row.width.saturating_sub(info_w + sep_total);
    // P198: 2:1 Candle:RS over the combined chart content width. Deterministic
    // integer split: candle takes floor(2*W/3), RS takes the remainder, so
    // candle_width + rs_width == chart_total (no lost cells).
    let candle_w = ((chart_total as u32 * 2) / 3) as u16;
    let rs_w = chart_total - candle_w;

    let mut x = row.x;

    // Info column
    let info = Rect {
        x,
        y: row.y,
        width: info_w.min(row.width),
        height: row.height,
    };
    x += info.width + SEPARATOR_WIDTH;

    // Intraday chart column (Candle, ~2/3) beside Info
    let intraday_chart = Rect {
        x,
        y: row.y,
        width: candle_w,
        height: row.height,
    };
    x += intraday_chart.width + SEPARATOR_WIDTH;

    // RS chart column (~1/3) rightmost
    let rs_chart = Rect {
        x,
        y: row.y,
        width: rs_w,
        height: row.height,
    };

    RowRects {
        info,
        rs_chart,
        intraday_chart,
    }
}

/// Compute the full chart panel layout (header + 4 symbol rows) within `inner_area`.
///
/// `inner_area` is the full area allocated to the chart panel (including header).
/// `info_width_hint` is the measured width of the Symbol/Last/Change% text
/// for the current row (clamped internally).
pub fn compute_chart_panel_layout(inner_area: Rect, info_width_hint: u16) -> ChartPanelLayout {
    let header_h = HEADER_HEIGHT.min(inner_area.height);
    let header = Rect {
        x: inner_area.x,
        y: inner_area.y,
        width: inner_area.width,
        height: header_h,
    };
    let body_area = Rect {
        x: inner_area.x,
        y: inner_area.y + header_h,
        width: inner_area.width,
        height: inner_area.height.saturating_sub(header_h),
    };
    let row_rects = split_rows(body_area);
    let mut rows = [RowRects::default(); 4];

    for (i, row_rect) in row_rects.iter().enumerate() {
        rows[i] = split_row_columns(*row_rect, info_width_hint);
    }

    ChartPanelLayout { header, rows }
}

/// Determine the display mode for the panel based on the first row's width.
pub fn panel_display_mode(inner_area: Rect) -> RowDisplayMode {
    RowDisplayMode::from_width(inner_area.width)
}

// ──────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── Height division ──

    #[test]
    fn height_divisible_by_4() {
        let area = Rect::new(0, 0, 120, 20);
        let rows = split_rows(area);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].height, 5);
        assert_eq!(rows[1].height, 5);
        assert_eq!(rows[2].height, 5);
        assert_eq!(rows[3].height, 5);
        let total: u16 = rows.iter().map(|r| r.height).sum();
        assert_eq!(total, area.height);
    }

    #[test]
    fn height_remainder_1() {
        let area = Rect::new(0, 0, 120, 13);
        let rows = split_rows(area);
        let heights: Vec<u16> = rows.iter().map(|r| r.height).collect();
        assert_eq!(heights, vec![4, 3, 3, 3]);
        let total: u16 = rows.iter().map(|r| r.height).sum();
        assert_eq!(total, area.height);
    }

    #[test]
    fn height_remainder_2() {
        let area = Rect::new(0, 0, 120, 14);
        let rows = split_rows(area);
        let heights: Vec<u16> = rows.iter().map(|r| r.height).collect();
        assert_eq!(heights, vec![4, 4, 3, 3]);
        let total: u16 = rows.iter().map(|r| r.height).sum();
        assert_eq!(total, area.height);
    }

    #[test]
    fn height_remainder_3() {
        let area = Rect::new(0, 0, 120, 15);
        let rows = split_rows(area);
        let heights: Vec<u16> = rows.iter().map(|r| r.height).collect();
        assert_eq!(heights, vec![4, 4, 4, 3]);
        let total: u16 = rows.iter().map(|r| r.height).sum();
        assert_eq!(total, area.height);
    }

    #[test]
    fn no_overlap_no_gap() {
        let area = Rect::new(5, 3, 100, 18);
        let rows = split_rows(area);
        for i in 0..4 {
            assert_eq!(rows[i].x, area.x);
            assert_eq!(rows[i].width, area.width);
            if i > 0 {
                assert_eq!(rows[i].y, rows[i - 1].y + rows[i - 1].height);
            }
        }
        assert_eq!(rows[3].y + rows[3].height, area.y + area.height);
    }

    #[test]
    fn zero_height_does_not_panic() {
        let area = Rect::new(0, 0, 100, 0);
        let rows = split_rows(area);
        assert_eq!(rows.iter().map(|r| r.height).sum::<u16>(), 0);
    }

    // ── Column split ──

    #[test]
    fn column_split_info_clamped() {
        let row = Rect::new(0, 0, 100, 5);
        // info_width_hint = 10 → clamped to 22
        let cols = split_row_columns(row, 10);
        assert_eq!(cols.info.width, INFO_COLUMN_MIN_WIDTH);
        // info_width_hint = 50 → clamped to 30
        let cols2 = split_row_columns(row, 50);
        assert_eq!(cols2.info.width, INFO_COLUMN_MAX_WIDTH);
    }

    #[test]
    fn column_split_two_to_one() {
        let row = Rect::new(0, 0, 100, 5);
        let cols = split_row_columns(row, 24); // info=24
                                               // chart_total = 100 - 24 - 2 = 74 → candle = floor(2*74/3)=49, rs = 25
        assert_eq!(cols.info.width, 24);
        assert_eq!(cols.intraday_chart.width, 49);
        assert_eq!(cols.rs_chart.width, 25);
        assert_eq!(cols.intraday_chart.width + cols.rs_chart.width, 74);
    }

    #[test]
    fn odd_remainder_keeps_candle_2to1_conserved() {
        let row = Rect::new(0, 0, 101, 5);
        let cols = split_row_columns(row, 24); // info=24
                                               // chart_total = 101 - 24 - 2 = 75 → candle=50, rs=25
        assert_eq!(cols.intraday_chart.width, 50);
        assert_eq!(cols.rs_chart.width, 25);
        assert_eq!(cols.intraday_chart.width + cols.rs_chart.width, 75);
    }

    #[test]
    fn columns_are_disjoint() {
        let row = Rect::new(5, 3, 100, 5);
        let cols = split_row_columns(row, 24);
        // P197: Candle/K-line (intraday) sits beside Info; RS is rightmost.
        assert!(cols.info.x < cols.intraday_chart.x);
        assert!(cols.intraday_chart.x < cols.rs_chart.x);
        assert_eq!(
            cols.info.x + cols.info.width + SEPARATOR_WIDTH,
            cols.intraday_chart.x
        );
        assert_eq!(
            cols.intraday_chart.x + cols.intraday_chart.width + SEPARATOR_WIDTH,
            cols.rs_chart.x
        );
    }

    // P197 L1/L2 — RS occupies Candle's former (rightmost) visual slot and
    // Candle occupies RS's former (beside-Info) slot.
    #[test]
    fn swapped_columns_place_rs_right_and_intraday_left() {
        let row = Rect::new(0, 0, 100, 5);
        let cols = split_row_columns(row, 24);
        assert!(
            cols.rs_chart.x > cols.intraday_chart.x,
            "RS right of Candle"
        );
        assert!(cols.intraday_chart.x > cols.info.x, "Candle beside Info");
        // Both remain disjoint and non-overlapping.
        assert!(
            cols.rs_chart.x >= cols.intraday_chart.x + cols.intraday_chart.width,
            "no overlap between RS and Candle"
        );
    }

    // P198 W1 — normal width: Candle ≈ 2 × RS (only integer rounding difference).
    #[test]
    fn w1_candle_about_twice_rs() {
        for width in [65u16, 90, 100, 120, 160] {
            let row = Rect::new(0, 0, width, 5);
            let cols = split_row_columns(row, 24);
            let candle = cols.intraday_chart.width as f64;
            let rs = cols.rs_chart.width as f64;
            if candle + rs == 0.0 {
                continue;
            }
            let ratio = candle / rs;
            assert!(
                (ratio - 2.0).abs() < 0.11,
                "width {width}: candle/rs ratio {ratio}"
            );
        }
    }

    // P198 W2 — width conservation: candle + rs == combined chart content width.
    #[test]
    fn w2_width_conserved() {
        for width in [64u16, 65, 66, 89, 90, 101, 120] {
            let row = Rect::new(0, 0, width, 5);
            let cols = split_row_columns(row, 24);
            let chart_total = width.saturating_sub(cols.info.width + SEPARATOR_WIDTH * 2);
            assert_eq!(
                cols.intraday_chart.width + cols.rs_chart.width,
                chart_total,
                "width {width}"
            );
        }
    }

    // P198 W3 — visual order Info.x < Candle.x < RS.x when there is chart space.
    #[test]
    fn w3_visual_order() {
        let row = Rect::new(0, 0, 120, 5);
        let cols = split_row_columns(row, 24);
        assert!(cols.info.x < cols.intraday_chart.x);
        assert!(cols.intraday_chart.x < cols.rs_chart.x);
        assert!(cols.intraday_chart.width > 0 && cols.rs_chart.width > 0);
    }

    // P198 W4 — intraday_chart is Candle, rs_chart is RS (mapping unchanged).
    #[test]
    fn w4_mapping_unchanged() {
        let row = Rect::new(0, 0, 120, 5);
        let cols = split_row_columns(row, 24);
        assert_ne!(cols.intraday_chart, cols.rs_chart);
        assert!(cols.intraday_chart.width >= cols.rs_chart.width);
    }

    // P198 W5 — odd widths (not divisible by 3): deterministic rounding, no
    // overlap, no lost cell.
    #[test]
    fn w5_odd_widths() {
        for width in [65u16, 67, 71, 73, 101] {
            let row = Rect::new(0, 0, width, 5);
            let cols = split_row_columns(row, 24);
            let chart_total = width.saturating_sub(cols.info.width + SEPARATOR_WIDTH * 2);
            assert_eq!(cols.intraday_chart.width + cols.rs_chart.width, chart_total);
            assert_eq!(
                cols.rs_chart.x,
                cols.intraday_chart.x + cols.intraday_chart.width + SEPARATOR_WIDTH
            );
        }
    }

    // P198 W6 — responsive boundaries: no panic, valid rects, no overlap.
    #[test]
    fn w6_responsive_boundaries() {
        for width in [0u16, 1, 30, 64, 65, 89, 90] {
            let row = Rect::new(0, 0, width, 5);
            let cols = split_row_columns(row, 22);
            // Ordering holds even when a chart collapses to zero width.
            assert!(cols.info.x <= cols.intraday_chart.x);
            assert!(cols.intraday_chart.x <= cols.rs_chart.x);
            // Combined visible chart content never exceeds the row.
            assert!(cols.info.width + cols.intraday_chart.width + cols.rs_chart.width <= row.width);
            // When both charts render, they are disjoint (no overlap).
            if cols.intraday_chart.width > 0 && cols.rs_chart.width > 0 {
                assert_eq!(
                    cols.rs_chart.x,
                    cols.intraday_chart.x + cols.intraday_chart.width + SEPARATOR_WIDTH
                );
            }
        }
        // Zero / single-column panels still do not panic.
        let area = Rect::new(0, 0, 0, 0);
        let _ = compute_chart_panel_layout(area, 24);
        let area2 = Rect::new(0, 0, 1, 4);
        let _ = compute_chart_panel_layout(area2, 22);
    }

    #[test]
    fn very_narrow_row_does_not_panic() {
        let row = Rect::new(0, 0, 20, 5);
        let cols = split_row_columns(row, 22);
        // width = 20, info = min(22, 20) = 20
        assert_eq!(cols.info.width, 20);
        // chart_total = 20 - 20 - 2 = 0 — safe
        assert_eq!(cols.rs_chart.width, 0);
        assert_eq!(cols.intraday_chart.width, 0);
    }

    // ── Full panel layout ──

    #[test]
    fn panel_4_rows_exactly_fill_area() {
        let area = Rect::new(2, 1, 120, 23);
        let layout = compute_chart_panel_layout(area, 24);
        // Header consumes HEADER_HEIGHT, rows fill the rest
        assert_eq!(layout.header.height, HEADER_HEIGHT);
        assert_eq!(layout.header.y, area.y);
        assert_eq!(layout.header.x, area.x);
        assert_eq!(layout.header.width, area.width);
        let rows_total: u16 = layout.rows.iter().map(|r| r.info.height).sum();
        assert_eq!(layout.header.height + rows_total, area.height);
        assert_eq!(layout.rows[0].info.y, area.y + HEADER_HEIGHT);
        assert_eq!(
            layout.rows[3].info.y + layout.rows[3].info.height,
            area.y + area.height
        );
    }

    #[test]
    fn panel_header_is_first_row() {
        let area = Rect::new(0, 0, 120, 20);
        let layout = compute_chart_panel_layout(area, 24);
        assert_eq!(layout.header.y, area.y);
        assert!(layout.rows[0].info.y > layout.header.y);
        assert!(layout.header.height <= HEADER_HEIGHT);
    }

    #[test]
    fn panel_rows_have_consistent_column_widths() {
        let area = Rect::new(0, 0, 120, 23);
        let layout = compute_chart_panel_layout(area, 24);
        for row in &layout.rows {
            assert_eq!(row.info.width, 24);
            // P198: Candle ≈ 2/3, RS ≈ 1/3 of the combined chart width.
            assert_eq!(
                row.intraday_chart.width,
                ((row.intraday_chart.width + row.rs_chart.width) as u32 * 2 / 3) as u16
            );
            assert_eq!(
                row.info.width
                    + SEPARATOR_WIDTH * 2
                    + row.intraday_chart.width
                    + row.rs_chart.width,
                area.width
            );
        }
    }

    // ── Responsive mode ──

    #[test]
    fn full_mode_threshold() {
        assert_eq!(RowDisplayMode::from_width(90), RowDisplayMode::Full);
        assert_eq!(RowDisplayMode::from_width(120), RowDisplayMode::Full);
    }

    #[test]
    fn compact_mode_threshold() {
        assert_eq!(RowDisplayMode::from_width(65), RowDisplayMode::Compact);
        assert_eq!(RowDisplayMode::from_width(80), RowDisplayMode::Compact);
        assert_eq!(RowDisplayMode::from_width(89), RowDisplayMode::Compact);
    }

    #[test]
    fn narrow_mode_threshold() {
        assert_eq!(RowDisplayMode::from_width(64), RowDisplayMode::Narrow);
        assert_eq!(RowDisplayMode::from_width(30), RowDisplayMode::Narrow);
        assert_eq!(RowDisplayMode::from_width(0), RowDisplayMode::Narrow);
    }

    // ── Edge cases ──

    #[test]
    fn zero_area_does_not_panic() {
        let area = Rect::new(0, 0, 0, 0);
        let layout = compute_chart_panel_layout(area, 24);
        // All rects should have zero area
        for row in &layout.rows {
            assert_eq!(row.info.area(), 0);
        }
    }

    #[test]
    fn single_column_width_is_safe() {
        let area = Rect::new(0, 0, 1, 4);
        let layout = compute_chart_panel_layout(area, 22);
        for row in &layout.rows {
            assert_eq!(row.info.width, 1);
            assert_eq!(row.rs_chart.width, 0);
            assert_eq!(row.intraday_chart.width, 0);
        }
    }
}
