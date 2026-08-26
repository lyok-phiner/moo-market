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
    // P227 — one point per Min3 slot: minute 0 -> slot 0, minute 389 -> slot 129.
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.004)),
        (389, SeriesPointKind::Valid, Some(-0.004)),
    ]);
    let model = rs_intraday_render_model(&s, viewport());
    assert_eq!(model.session_minutes, RS_MIN3_SESSION_SLOTS);
    assert_eq!(model.plot_width, 390);
    assert_eq!(model.reference_line, Some(ReferenceLineSpec { value: 0.0 }));
    let domain = model.y_domain.unwrap();
    assert!(domain.min < -PAD, "data minimum receives padding");
    assert!(domain.max > PAD, "data maximum receives padding");
    assert!(domain.min < 0.0 && domain.max > 0.0, "zero remains visible");
    assert_eq!(model.revision, Some(5));
    // x mapping over 130 slots: slot 0 -> x 0, slot 129 -> x W-1 = 389.
    let points: Vec<RenderPoint> = model
        .segments
        .iter()
        .flat_map(|s| s.points.iter())
        .copied()
        .collect();
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].x, 0.0);
    assert_eq!(points[1].x, 389.0);
}

#[test]
fn positive_rs_maps_above_zero_negative_below() {
    // Distinct slots: slot 0 (minutes 0..2) and slot 1 (minutes 3..5).
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.004)),
        (3, SeriesPointKind::Valid, Some(-0.004)),
    ]);
    let model = rs_intraday_render_model(&s, viewport());
    let points: Vec<RenderPoint> = model
        .segments
        .iter()
        .flat_map(|s| s.points.iter())
        .copied()
        .collect();
    assert_eq!(points.len(), 2, "two Min3 slots");
    // height 20 → zero-axis y = 9.5 (center).
    let zero_y = 9.5;
    // +0.004 within ±0.0044 → above the zero line.
    assert!(points[0].y < zero_y, "positive value maps above zero");
    // −0.004 within ±0.0044 → below the zero line.
    assert!(points[1].y > zero_y, "negative value maps below zero");

    // Adaptive padding keeps the extrema safely inside the drawable range rather
    // than placing them on row 0/height-1 (which would clip a thick stroke).
    let extremes = series(vec![
        (0, SeriesPointKind::Valid, Some(PAD)),
        (3, SeriesPointKind::Valid, Some(-PAD)),
    ]);
    let model = rs_intraday_render_model(&extremes, viewport());
    let points: Vec<RenderPoint> = model
        .segments
        .iter()
        .flat_map(|s| s.points.iter())
        .copied()
        .collect();
    assert!(points[0].y > 0.0 && points[0].y < 19.0);
    assert!(points[1].y > 0.0 && points[1].y < 19.0);
}

#[test]
fn missing_and_invalid_break_segments() {
    // A fully-blank Min3 slot (all 3 minutes missing/invalid) breaks the line.
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.004)), // slot 0 valid
        (3, SeriesPointKind::Missing, None),
        (4, SeriesPointKind::Missing, None),
        (5, SeriesPointKind::Missing, None), // slot 1 fully blank
        (6, SeriesPointKind::Valid, Some(0.002)), // slot 2 valid
        (9, SeriesPointKind::Invalid, None),
        (10, SeriesPointKind::Invalid, None),
        (11, SeriesPointKind::Invalid, None), // slot 3 fully invalid (blank)
        (12, SeriesPointKind::Valid, Some(0.001)), // slot 4 valid
    ]);
    let model = rs_intraday_render_model(&s, viewport());
    assert_eq!(
        model.segments.len(),
        3,
        "valid slots 0,2,4 are three disconnected segments"
    );
}

#[test]
fn pending_never_becomes_point_and_breaks() {
    // A fully-pending Min3 slot never becomes a point and breaks the line.
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.004)), // slot 0 valid
        (3, SeriesPointKind::Pending, None),
        (4, SeriesPointKind::Pending, None),
        (5, SeriesPointKind::Pending, None), // slot 1 pending -> blank
        (6, SeriesPointKind::Valid, Some(0.003)), // slot 2 valid
    ]);
    let model = rs_intraday_render_model(&s, viewport());
    assert_eq!(model.segments.len(), 2);
    assert_eq!(model.segments[0].points.len(), 1);
    assert_eq!(model.segments[1].points.len(), 1);
}

#[test]
fn future_minutes_are_blank() {
    // Data only up to minute 2 (slot 0); minutes beyond are Future → not emitted.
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
    assert_eq!(points.len(), 1, "minutes 0..2 collapse into one Min3 slot");
    assert!(
        points.iter().all(|p| p.x <= 0.0),
        "no points beyond completed slot"
    );
    assert_eq!(model.last_index, Some(0));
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
fn header_single_line_title_formatting() {
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.0012)),
        (1, SeriesPointKind::Valid, Some(-0.0004)),
    ]);
    let header = rs_chart_header(&s, None).unwrap();
    // P233: single-line title = benchmark + signed percent of latest valid.
    assert_eq!(header.title, "QQQ -0.04%");
}

#[test]
fn header_uses_latest_valid_minute() {
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(0.0012)),
        (1, SeriesPointKind::Missing, None),
        (2, SeriesPointKind::Valid, Some(0.003)),
    ]);
    let header = rs_chart_header(&s, None).unwrap();
    assert_eq!(header.title, "QQQ +0.30%");
}

#[test]
fn header_none_without_valid_data() {
    let s = series(vec![(0, SeriesPointKind::Pending, None)]);
    assert!(rs_chart_header(&s, None).is_none());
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
    assert!(!rs_header_visible(2));
    assert!(rs_header_visible(3), "1 header row + 2 pixel rows minimum");
    assert_eq!(rs_pixel_rows(3), 2);
    assert_eq!(rs_pixel_rows(4), 3);
    assert_eq!(
        rs_pixel_rows(2),
        2,
        "below threshold: full height pixel area"
    );
}

/// TUI legend: the header title always names the benchmark.
#[test]
fn tui_header_contains_benchmark() {
    let s = series(vec![(0, SeriesPointKind::Valid, Some(0.0012))]);
    let header = rs_chart_header(&s, None).unwrap();
    assert!(
        header.title.contains("QQQ"),
        "legend title must name the benchmark: {}",
        header.title
    );
}

// ──────────────────────────────────────────────
// P233 — single-line title: <BENCHMARK> <SIGNED_PERCENT>
// ──────────────────────────────────────────────

#[test]
fn p233_title_is_benchmark_plus_positive_percent() {
    let s = series(vec![(0, SeriesPointKind::Valid, Some(0.123))]);
    let header = rs_chart_header(&s, None).unwrap();
    assert_eq!(header.title, "QQQ +12.30%");
}

#[test]
fn p233_title_is_benchmark_plus_negative_percent() {
    let s = series(vec![(0, SeriesPointKind::Valid, Some(-0.048))]);
    let header = rs_chart_header(&s, None).unwrap();
    assert_eq!(header.title, "QQQ -4.80%");
}

#[test]
fn p233_title_updates_with_benchmark_change() {
    // Build a series with IGV as benchmark to verify dynamic benchmark name.
    let mut s = series(vec![(0, SeriesPointKind::Valid, Some(0.05))]);
    s.benchmark = Symbol::parse_qualified("US.IGV").unwrap();
    let header = rs_chart_header(&s, None).unwrap();
    assert_eq!(header.title, "IGV +5.00%");
}

#[test]
fn p233_title_has_no_legacy_prefix() {
    let s = series(vec![(0, SeriesPointKind::Valid, Some(0.001))]);
    let header = rs_chart_header(&s, None).unwrap();
    assert!(
        !header.title.contains("RS"),
        "no RS prefix: {}",
        header.title
    );
    assert!(
        !header.title.contains("vs"),
        "no 'vs' wording: {}",
        header.title
    );
    assert!(
        !header.title.contains("Relative"),
        "no 'Relative' label: {}",
        header.title
    );
}

#[test]
fn p233_header_rows_is_one() {
    assert_eq!(RS_HEADER_ROWS, 1);
}

// ──────────────────────────────────────────────
// P227 — Min3 aggregation + alignment
// ──────────────────────────────────────────────

fn obs(minute: u16, value: Option<f64>) -> (u16, Option<f64>, bool) {
    (minute, value, value.is_some())
}

#[test]
fn aggregate_rs_to_min3_takes_last_valid_per_slot() {
    // slot 0 (minutes 0..2): latest valid = 1.2
    let out = aggregate_rs_to_min3(&[obs(0, Some(1.0)), obs(1, Some(1.1)), obs(2, Some(1.2))]);
    assert_eq!(out[0], (0, Some(1.2), true));
    // slot 1 (minutes 3..5): latest valid = 1.5
    let out = aggregate_rs_to_min3(&[obs(3, Some(1.3)), obs(4, Some(1.4)), obs(5, Some(1.5))]);
    assert_eq!(out[1], (1, Some(1.5), true));
}

#[test]
fn aggregate_rs_to_min3_missing_middle_uses_last_available() {
    // minute 3 valid, 4 blank, 5 valid -> slot 1 = minute 5 value.
    let out = aggregate_rs_to_min3(&[obs(3, Some(1.0)), obs(4, None), obs(5, Some(1.5))]);
    assert_eq!(out[1], (1, Some(1.5), true));
}

#[test]
fn aggregate_rs_to_min3_all_blank_slot_stays_blank() {
    let out = aggregate_rs_to_min3(&[obs(3, None), obs(4, None), obs(5, None)]);
    assert_eq!(out[1], (1, None, false));
    let out = aggregate_rs_to_min3(&[]);
    assert!(out.iter().all(|(_, v, ok)| v.is_none() && !ok));
}

#[test]
fn aggregate_rs_to_min3_forming_updates_in_place() {
    let a = aggregate_rs_to_min3(&[obs(6, Some(2.0))]);
    assert_eq!(a[2], (2, Some(2.0), true));
    let b = aggregate_rs_to_min3(&[obs(6, Some(2.0)), obs(7, Some(2.5))]);
    assert_eq!(
        b[2],
        (2, Some(2.5), true),
        "same Min3 slot updated in place; count stable"
    );
}

#[test]
fn aggregate_rs_to_min3_full_session_is_130_slots() {
    let pts: Vec<(u16, Option<f64>, bool)> = (0..390).map(|m| obs(m, Some(m as f64))).collect();
    let out = aggregate_rs_to_min3(&pts);
    assert_eq!(out.len(), RS_MIN3_SESSION_SLOTS as usize);
    assert_eq!(out[0], (0, Some(2.0), true)); // slot 0 latest = minute 2
    assert_eq!(out[129], (129, Some(389.0), true)); // slot 129 latest = minute 389
}

#[test]
fn aggregate_rs_to_min3_candle_alignment() {
    // Candle minute 0 -> slot 0 == RS minutes 0..2 -> slot 0.
    for minute in [0u16, 1, 2] {
        assert_eq!(minute / 3, 0, "MinMinute {minute} -> slot 0");
    }
    // Candle minute 387 -> slot 129 == RS minutes 387..389 -> slot 129.
    for minute in [387u16, 388, 389] {
        assert_eq!(minute / 3, 129, "minute {minute} -> slot 129");
    }
    let out = aggregate_rs_to_min3(&[obs(0, Some(1.0)), obs(389, Some(2.0))]);
    assert_eq!(out[0].0, 0);
    assert_eq!(out[129].0, 129);
}

#[test]
fn rs_aggregated_direction_coloring_over_min3_slots() {
    use crate::tui::presentation::timeline::TrendDirection::{Down, Flat, Up};
    let s = series(vec![
        (0, SeriesPointKind::Valid, Some(1.0)), // slot 0
        (3, SeriesPointKind::Valid, Some(1.2)), // slot 1
        (6, SeriesPointKind::Valid, Some(1.1)), // slot 2
        (9, SeriesPointKind::Valid, Some(1.1)), // slot 3
    ]);
    let model = rs_intraday_render_model(&s, viewport());
    assert_eq!(model.segments.len(), 1);
    let seg = &model.segments[0];
    assert_eq!(seg.points.len(), 4, "one point per Min3 slot");
    assert_eq!(
        seg.trend,
        vec![Up, Down, Flat],
        "directions compare adjacent Min3 points"
    );
}

// P228 — adaptive data domain tests.

#[test]
fn adaptive_domain_all_negative_uses_data_range_and_keeps_zero() {
    let domain = adaptive_rs_y_domain([-1.0, -0.8, -0.6].into_iter());
    assert!(domain.min < -1.0);
    assert!(domain.max >= 0.0);
    assert!(domain.max < 0.1, "zero stays near the upper edge");
    assert!(domain.min < domain.max);
}

#[test]
fn adaptive_domain_all_positive_uses_data_range_and_keeps_zero() {
    let domain = adaptive_rs_y_domain([0.6, 0.8, 1.0].into_iter());
    assert!(domain.min <= 0.0);
    assert!(domain.min > -0.1, "zero stays near the lower edge");
    assert!(domain.max > 1.0);
    assert!(domain.min < domain.max);
}

#[test]
fn adaptive_domain_cross_zero_is_asymmetric_when_data_is() {
    let domain = adaptive_rs_y_domain([-0.4, 0.2, 1.2].into_iter());
    assert!(domain.min < -0.4);
    assert!(domain.max > 1.2);
    assert!(domain.min < 0.0 && domain.max > 0.0);
    assert!((domain.max.abs() - domain.min.abs()).abs() > 0.1);
}

#[test]
fn adaptive_domain_flat_nonzero_and_zero_are_safe() {
    let flat = adaptive_rs_y_domain([0.8, 0.8, 0.8].into_iter());
    assert!(flat.min < 0.0 && flat.max > 0.8 && flat.min < flat.max);
    let zero = adaptive_rs_y_domain([0.0, 0.0, 0.0].into_iter());
    assert!(zero.min < 0.0 && zero.max > 0.0 && zero.min < zero.max);
}

#[test]
fn adaptive_domain_ignores_invalid_and_empty_values() {
    let domain = adaptive_rs_y_domain([f64::NAN, f64::INFINITY, -0.2].into_iter());
    assert!(domain.min < -0.2 && domain.max >= 0.0);
    let fallback = adaptive_rs_y_domain(std::iter::empty());
    assert!(fallback.min < 0.0 && fallback.max > 0.0);
}

#[test]
fn adaptive_model_uses_vertical_space_for_one_sided_data_and_keeps_zero() {
    let negative = series(vec![
        (0, SeriesPointKind::Valid, Some(-1.0)),
        (3, SeriesPointKind::Valid, Some(-0.8)),
        (6, SeriesPointKind::Valid, Some(-0.6)),
    ]);
    let model = rs_intraday_render_model(
        &negative,
        ViewportSize {
            width: 100,
            height: 20,
        },
    );
    let ys: Vec<f64> = model
        .segments
        .iter()
        .flat_map(|segment| segment.points.iter().map(|point| point.y))
        .collect();
    assert!(ys.iter().copied().fold(f64::INFINITY, f64::min) >= 1.0);
    assert!(ys.iter().copied().fold(f64::NEG_INFINITY, f64::max) <= 17.0);
    assert!(
        ys.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - ys.iter().copied().fold(f64::INFINITY, f64::min)
            > 5.0
    );

    let domain = model.y_domain.unwrap();
    let zero_y = (1.0 - (0.0 - domain.min) / (domain.max - domain.min)) * 19.0;
    assert!(
        (0.0..=19.0).contains(&zero_y),
        "zero reference stays visible"
    );
}
