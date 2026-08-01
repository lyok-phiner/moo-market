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
mod tests {
    use super::*;
    use crate::curve::SessionMinute;
    use crate::tui::presentation::timeline::RenderPoint;
    use crate::tui_rs_data::{RSIntradayPoint, RSVerticalRange, RSZeroAxis};
    use moo_domain::Symbol;

    const PAD: f64 = 0.0044; // 0.004 × 1.10

    fn series(points: Vec<(u16, SeriesPointKind, Option<f64>)>) -> RSIntradaySeries {
        let completed_minute = points
            .iter()
            .map(|(minute, _, _)| *minute)
            .max()
            .filter(|_| !points.is_empty());
        RSIntradaySeries {
            symbol: Symbol::parse_qualified("US.AAPL").unwrap(),
            benchmark: Symbol::parse_qualified("US.QQQ").unwrap(),
            session_date: crate::curve::SessionDate {
                year: 2024,
                month: 1,
                day: 2,
            },
            points: points
                .into_iter()
                .map(|(minute, kind, value)| RSIntradayPoint {
                    minute: SessionMinute(minute),
                    kind,
                    value,
                })
                .collect(),
            completed_minute,
            vertical_range: RSVerticalRange {
                min: -PAD,
                max: PAD,
                max_abs: PAD,
            },
            zero_axis: RSZeroAxis { zero_value: 0.0 },
            revision: 5,
        }
    }
    fn viewport() -> ViewportSize {
        ViewportSize {
            width: 390,
            height: 20,
        }
    }

    #[test]
    fn adapter_uses_shared_session_axis_and_zero_reference() {
        let s = series(vec![
            (0, SeriesPointKind::Valid, Some(0.004)),
            (389, SeriesPointKind::Valid, Some(-0.004)),
        ]);
        let model = rs_intraday_render_model(&s, viewport());
        assert_eq!(model.session_minutes, 390);
        assert_eq!(model.plot_width, 390);
        assert_eq!(model.reference_line, Some(ReferenceLineSpec { value: 0.0 }));
        assert_eq!(
            model.y_domain,
            Some(NumericRange {
                min: -PAD,
                max: PAD
            })
        );
        assert_eq!(model.revision, Some(5));
        // x mapping identical to the price chart: minute 0 → x 0, minute 389 → x 389.
        let points: Vec<RenderPoint> = model
            .segments
            .iter()
            .flat_map(|s| s.points.iter())
            .copied()
            .collect();
        assert_eq!(points[0].x, 0.0);
        assert_eq!(points[1].x, 389.0);
    }

    #[test]
    fn positive_rs_maps_above_zero_negative_below() {
        let s = series(vec![
            (0, SeriesPointKind::Valid, Some(0.004)),
            (1, SeriesPointKind::Valid, Some(-0.004)),
        ]);
        let model = rs_intraday_render_model(&s, viewport());
        let points: Vec<RenderPoint> = model
            .segments
            .iter()
            .flat_map(|s| s.points.iter())
            .copied()
            .collect();
        // height 20 → zero-axis y = 9.5 (center).
        let zero_y = 9.5;
        // +0.004 within ±0.0044 → above the zero line.
        assert!(points[0].y < zero_y, "positive value maps above zero");
        // −0.004 within ±0.0044 → below the zero line.
        assert!(points[1].y > zero_y, "negative value maps below zero");

        // The padded extremes map exactly to top/bottom pixels.
        let extremes = series(vec![
            (0, SeriesPointKind::Valid, Some(PAD)),
            (1, SeriesPointKind::Valid, Some(-PAD)),
        ]);
        let model = rs_intraday_render_model(&extremes, viewport());
        let points: Vec<RenderPoint> = model
            .segments
            .iter()
            .flat_map(|s| s.points.iter())
            .copied()
            .collect();
        assert_eq!(points[0].y, 0.0, "range.max maps to top pixel");
        assert_eq!(points[1].y, 19.0, "range.min maps to bottom pixel");
    }

    #[test]
    fn missing_and_invalid_break_segments() {
        let s = series(vec![
            (0, SeriesPointKind::Valid, Some(0.004)),
            (1, SeriesPointKind::Missing, None),
            (2, SeriesPointKind::Valid, Some(0.003)),
            (3, SeriesPointKind::Invalid, None),
            (4, SeriesPointKind::Valid, Some(0.002)),
        ]);
        let model = rs_intraday_render_model(&s, viewport());
        assert_eq!(
            model.segments.len(),
            3,
            "each non-valid minute breaks the line"
        );
    }

    #[test]
    fn pending_never_becomes_point_and_breaks() {
        let s = series(vec![
            (0, SeriesPointKind::Valid, Some(0.004)),
            (1, SeriesPointKind::Pending, None),
            (2, SeriesPointKind::Valid, Some(0.003)),
        ]);
        let model = rs_intraday_render_model(&s, viewport());
        assert_eq!(model.segments.len(), 2);
        assert_eq!(model.segments[0].points.len(), 1);
        assert_eq!(model.segments[1].points.len(), 1);
    }

    #[test]
    fn future_minutes_are_blank() {
        // Data only up to minute 2; minutes beyond are Future → not emitted.
        let s = series(vec![
            (0, SeriesPointKind::Valid, Some(0.004)),
            (1, SeriesPointKind::Valid, Some(0.003)),
            (2, SeriesPointKind::Valid, Some(0.002)),
        ]);
        let model = rs_intraday_render_model(&s, viewport());
        let points: Vec<RenderPoint> = model
            .segments
            .iter()
            .flat_map(|s| s.points.iter())
            .copied()
            .collect();
        assert_eq!(points.len(), 3);
        assert!(
            points.iter().all(|p| p.x <= 2.0),
            "no points beyond completed minute"
        );
        assert_eq!(model.last_index, Some(2));
    }

    #[test]
    fn empty_series_has_empty_status_and_no_segments() {
        let s = series(Vec::new());
        let model = rs_intraday_render_model(&s, viewport());
        assert_eq!(model.status, RenderStatus::Empty);
        assert!(model.segments.is_empty());
    }

    #[test]
    fn adapter_is_deterministic() {
        let s = series(vec![
            (0, SeriesPointKind::Valid, Some(0.004)),
            (5, SeriesPointKind::Valid, Some(-0.002)),
        ]);
        let a = rs_intraday_render_model(&s, viewport());
        let b = rs_intraday_render_model(&s, viewport());
        assert_eq!(a, b);
    }
}
