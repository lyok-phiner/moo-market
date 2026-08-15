//! RS1m Phase 000O.7 — RS intraday chart adapter to the shared pixel pipeline.
//!
//! Transforms the immutable `RSIntradaySeries` chart-data model into the
//! shared `TimelineRenderModel` consumed by the same pixel renderer as the
//! price intraday chart (`KittyPixelRenderer` / `rasterize_timeline` /
//! `render_timeline`). This is the ONLY adapter that turns RS series data
//! into renderer input; no second renderer is introduced.
//!
//! Axis semantics:
//! - horizontal: the shared session axis (`map_segments`, same math as the
//!   price chart: session_minutes = 390, minute → x);
//! - vertical: the zero-centered symmetric `RSVerticalRange` from the series
//!   (min → bottom pixel, 0.0 → center/zero axis, max → top pixel), with a
//!   `ReferenceLineSpec { value: 0.0 }` so the pixel/fallback renderers draw
//!   the always-present zero line;
//! - gaps: only `Valid` minutes become points; Pending/Missing/Invalid break
//!   segments (never connected, never interpolated); Future minutes beyond
//!   the completed minute are blank.

use super::geometry::map_segments;
use super::policy::{NumericRange, ReferenceLineSpec, RenderStatus};
use super::render_model::{RenderSegment, TimelineRenderModel};
use super::ViewportSize;
use crate::tui_rs_data::{RSIntradaySeries, SeriesPointKind};

/// The shared full regular session length (09:30–15:59, 390 minutes).
pub(crate) const RS_SESSION_MINUTES: u16 = 390;

/// Header rows reserved above the RS pixel chart for the title/latest-value
/// text legend (kept outside the shared pixel renderer).
pub(crate) const RS_HEADER_ROWS: u16 = 2;

/// Text legend for the RS1m chart (title + latest value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RsChartHeader {
    /// Chart title, e.g. `RS1m vs QQQ`.
    pub title: String,
    /// Latest valid value formatted as signed percent, e.g. `+0.12%`.
    pub latest: String,
}

/// Format the zero-centered cumulative relative-performance projection as a
/// signed percent label (`+1.23%`). `value` is `(cumulative_index - 1.0)`.
pub(crate) fn format_rs_value(value: f64) -> String {
    format!("{:+.2}%", value * 100.0)
}

/// Build the text legend for a series: `Some` when the series has any valid
/// point (title always, latest from the newest valid sample); `None` when the
/// chart has no data at all (the panel keeps the empty state).
pub(crate) fn rs_chart_header(series: &RSIntradaySeries) -> Option<RsChartHeader> {
    let benchmark_code = series
        .benchmark
        .as_str()
        .rsplit('.')
        .next()
        .unwrap_or(series.benchmark.as_str());
    let title = format!("RS1m vs {}", benchmark_code);
    let latest = series
        .points
        .iter()
        .rev()
        .find(|point| point.kind == SeriesPointKind::Valid)
        .and_then(|point| point.value)
        .map(format_rs_value);
    latest.map(|latest| RsChartHeader { title, latest })
}

/// Whether the text header fits above the RS pixel chart (needs room for the
/// header rows plus a usable pixel area).
pub(crate) fn rs_header_visible(total_height: u16) -> bool {
    total_height >= RS_HEADER_ROWS + 2
}

/// Height of the pixel chart area after reserving the text header rows.
pub(crate) fn rs_pixel_rows(total_height: u16) -> u16 {
    if rs_header_visible(total_height) {
        total_height - RS_HEADER_ROWS
    } else {
        total_height
    }
}

/// Build the shared pixel render model for one RS1m intraday chart.
///
/// Deterministic and side-effect free: only `series` and `viewport` are read.
pub(crate) fn rs_intraday_render_model(
    series: &RSIntradaySeries,
    viewport: ViewportSize,
) -> TimelineRenderModel {
    let values: Vec<(u16, f64, bool)> = series
        .points
        .iter()
        .map(|point| {
            let minute = point.minute.as_u16();
            match point.kind {
                SeriesPointKind::Valid => (minute, point.value.unwrap_or(f64::NAN), true),
                // Pending (never a point), Missing/Invalid (break the line)
                // and Future (blank) all break segments.
                _ => (minute, 0.0, false),
            }
        })
        .collect();

    let range = NumericRange {
        min: series.vertical_range.min,
        max: series.vertical_range.max,
    };
    let segments = map_segments(&values, RS_SESSION_MINUTES, Some(range), viewport);

    let first_valid = series
        .points
        .iter()
        .find(|point| point.kind == SeriesPointKind::Valid)
        .map(|point| point.minute.as_u16());

    TimelineRenderModel {
        exact_key: None,
        generation: Some(series.revision),
        revision: Some(series.revision),
        plot_width: viewport.width,
        plot_height: viewport.height,
        session_minutes: RS_SESSION_MINUTES,
        first_index: first_valid,
        last_index: series.completed_minute,
        future_slots_blank: true,
        y_domain: Some(range),
        segments,
        average_segments: Vec::new(),
        reference_line: Some(ReferenceLineSpec { value: 0.0 }),
        status: if series
            .points
            .iter()
            .any(|point| point.kind == SeriesPointKind::Valid)
        {
            RenderStatus::None
        } else {
            RenderStatus::Empty
        },
    }
}

#[cfg(test)]
#[path = "rs_adapter_tests.rs"]
mod tests;
