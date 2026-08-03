use super::*;
use crate::curve::SessionMinute;
use crate::tui::presentation::timeline::RenderPoint;
use crate::tui::presentation::timeline::ViewportSize;
use crate::tui_rs_data::{
    RSIntradayPoint, RSIntradaySeries, RSVerticalRange, RSZeroAxis, SeriesPointKind,
};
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
// ──────────────────────────────────────────────
// 000O.8 — Header / legend polish
// ──────────────────────────────────────────────

#[test]
fn header_title_and_latest_formatting() {
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.0012)),
        (1, SeriesPointKind::Valid, Some(-0.0004)),
    ]);
    let header = rs_chart_header(&s).unwrap();
    assert_eq!(header.title, "RS1m vs QQQ");
    // Latest valid value is the newest: −0.0004 → −0.04%.
    assert_eq!(header.latest, "-0.04%");
}

#[test]
fn header_uses_latest_valid_minute() {
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.0012)),
        (1, SeriesPointKind::Missing, None),
        (2, SeriesPointKind::Valid, Some(0.003)),
    ]);
    let header = rs_chart_header(&s).unwrap();
    assert_eq!(header.latest, "+0.30%");
}

#[test]
fn header_none_without_valid_data() {
    let s = series(vec![(0, SeriesPointKind::Pending, None)]);
    assert!(rs_chart_header(&s).is_none());
}

#[test]
fn format_rs_value_signed_percent() {
    assert_eq!(format_rs_value(0.0), "+0.00%");
    assert_eq!(format_rs_value(0.0012), "+0.12%");
    assert_eq!(format_rs_value(-0.005), "-0.50%");
    assert_eq!(format_rs_value(0.1), "+10.00%");
}

#[test]
fn header_rows_thresholds() {
    assert!(!rs_header_visible(0));
    assert!(!rs_header_visible(3));
    assert!(rs_header_visible(4), "2 header rows + 2 pixel rows minimum");
    assert_eq!(rs_pixel_rows(4), 2);
    assert_eq!(rs_pixel_rows(5), 3);
    assert_eq!(
        rs_pixel_rows(3),
        3,
        "below threshold: full height pixel area"
    );
}

/// TUI legend: the header title always names the benchmark.
#[test]
fn tui_header_contains_benchmark() {
    let s = series(vec![(0, SeriesPointKind::Valid, Some(0.0012))]);
    let header = rs_chart_header(&s).unwrap();
    assert!(
        header.title.contains("QQQ"),
        "legend title must name the benchmark: {}",
        header.title
    );
}
