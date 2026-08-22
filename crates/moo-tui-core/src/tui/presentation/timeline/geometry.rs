use super::{
    policy::{NumericRange, TimelinePresentationSpec},
    render_model::{trend_direction, RenderPoint, RenderSegment, TimelineRenderModel},
    TimelineWidgetModel,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ViewportSize {
    pub(crate) width: u16,
    pub(crate) height: u16,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TimelineGeometryAdapter;

impl TimelineGeometryAdapter {
    pub(crate) fn layout(
        &self,
        model: &TimelineWidgetModel,
        spec: &TimelinePresentationSpec,
        viewport: ViewportSize,
    ) -> TimelineRenderModel {
        let segments = map_segments(
            &model
                .ordered_points
                .iter()
                .enumerate()
                .map(|(index, p)| (p.session_index.unwrap_or(index as u16), p.price, p.valid))
                .collect::<Vec<_>>(),
            model.session_minutes,
            spec.y_domain,
            viewport,
        );
        let average_values = model
            .ordered_points
            .iter()
            .enumerate()
            .map(|(index, p)| {
                (
                    p.session_index.unwrap_or(index as u16),
                    p.average_price.unwrap_or(0.0),
                    p.average_price.is_some() && p.valid,
                )
            })
            .collect::<Vec<_>>();
        let average_segments = map_segments(
            &average_values,
            model.session_minutes,
            spec.y_domain,
            viewport,
        );
        if moo::timeline_handoff_trace::refresh_enabled() {
            tracing::info!(target: "timeline_refresh", stage = "TIMELINE_RENDERKEY_STATE", row_index = tracing::field::Empty, symbol = %model.symbol.code, exact_key = ?model_key(model), generation = ?model.generation, revision = ?model.revision, point_count = model.ordered_points.len(), latest_timestamp = ?model.ordered_points.last().map(|point| point.timestamp.as_str()), latest_price = ?model.latest_price, geometry_point_count = segments.iter().map(|segment| segment.points.len()).sum::<usize>(), latest_geometry_x = ?segments.iter().flat_map(|segment| segment.points.iter()).last().map(|point| point.x), latest_geometry_y = ?segments.iter().flat_map(|segment| segment.points.iter()).last().map(|point| point.y), "TIMELINE_REFRESH_TRACE");
        }
        tracing::info!(
            target: "timeline_pipeline",
            stage = "render_model",
            symbol = %model.symbol.code,
            status = ?spec.status,
            viewport_width = viewport.width,
            viewport_height = viewport.height,
            points = model.ordered_points.len(),
            segments = segments.len(),
            average_segments = average_segments.len(),
            has_domain = spec.y_domain.is_some(),
            "TIMELINE_PIPELINE_STAGE"
        );
        TimelineRenderModel {
            exact_key: model_key(model),
            generation: model.generation,
            revision: model.revision,
            plot_width: viewport.width,
            plot_height: viewport.height,
            session_minutes: model.session_minutes,
            first_index: model
                .ordered_points
                .iter()
                .find_map(|point| point.valid.then_some(point.session_index.unwrap_or(0))),
            last_index: model
                .ordered_points
                .iter()
                .rev()
                .find_map(|point| point.valid.then_some(point.session_index.unwrap_or(0))),
            future_slots_blank: model
                .ordered_points
                .iter()
                .skip_while(|point| point.valid)
                .all(|point| !point.valid),
            y_domain: spec.y_domain,
            segments,
            average_segments,
            reference_line: spec.reference_line,
            status: spec.status.clone(),
        }
    }
}

fn model_key(model: &TimelineWidgetModel) -> Option<moo::TimelineDatasetKey> {
    Some(moo::TimelineDatasetKey {
        symbol: model.symbol.clone(),
        requested_trading_date: model.trading_date.clone().unwrap_or_default(),
        interval: moo::TimelineInterval::OneMinute,
        session_scope: moo::TimelineSessionScope::Regular,
    })
}

pub(crate) fn map_segments(
    values: &[(u16, f64, bool)],
    session_minutes: u16,
    range: Option<NumericRange>,
    viewport: ViewportSize,
) -> Vec<RenderSegment> {
    if viewport.width == 0 || viewport.height == 0 || values.is_empty() {
        return Vec::new();
    }
    let Some(range) = range else {
        return Vec::new();
    };
    let session_minutes = session_minutes.max(1);
    let values = values
        .iter()
        .map(|(index, value, valid)| (*index, *value, *valid && value.is_finite()))
        .collect::<Vec<_>>();
    let denom = (range.max - range.min).max(f64::EPSILON);
    let mut segments = Vec::new();
    let mut current = Vec::new();
    let mut current_trend = Vec::new();
    let mut prev_value: Option<f64> = None;
    for (session_index, value, valid) in values.iter() {
        if !valid || !value.is_finite() {
            if !current.is_empty() {
                segments.push(RenderSegment {
                    points: std::mem::take(&mut current),
                    trend: std::mem::take(&mut current_trend),
                });
            }
            prev_value = None;
            continue;
        }
        let x = if session_minutes <= 1 {
            0.0
        } else {
            (*session_index as f64).min(session_minutes.saturating_sub(1) as f64)
                * viewport.width.saturating_sub(1) as f64
                / session_minutes.saturating_sub(1) as f64
        };
        let y = (1.0 - (*value - range.min) / denom).clamp(0.0, 1.0)
            * viewport.height.saturating_sub(1) as f64;
        if let Some(prev) = prev_value {
            current_trend.push(trend_direction(prev, *value));
        }
        current.push(RenderPoint { x, y });
        prev_value = Some(*value);
    }
    if !current.is_empty() {
        segments.push(RenderSegment {
            points: current,
            trend: current_trend,
        });
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::presentation::timeline::{
        TimelinePresentationPolicy, TimelineWidgetModel, TimelineWidgetStatus, WidgetPoint,
    };
    use moo::{Market, Security};
    fn model(points: Vec<WidgetPoint>) -> TimelineWidgetModel {
        TimelineWidgetModel {
            symbol: Security::new(Market::Us, "AAPL"),
            display_name: "AAPL".into(),
            trading_date: Some("2026-07-28".into()),
            session_label: Some("RTH".into()),
            session_minutes: 390,
            status: TimelineWidgetStatus::Ready,
            previous_close: None,
            latest_price: points.last().map(|p| p.price),
            price_change: None,
            price_change_percent: None,
            raw_min: points.iter().map(|p| p.price).reduce(f64::min),
            raw_max: points.iter().map(|p| p.price).reduce(f64::max),
            generation: Some(1),
            revision: Some(1),
            completed_revision: Some(1),
            live_revision: Some(0),
            forming_minute: None,
            tail_value: None,
            ordered_points: points,
        }
    }
    fn spec(m: &TimelineWidgetModel) -> TimelinePresentationSpec {
        TimelinePresentationPolicy::default().derive(m)
    }
    #[test]
    fn session_index_maps_to_fixed_full_session_axis() {
        let m = model(vec![
            WidgetPoint {
                timestamp: String::new(),
                session_index: Some(0),
                price: 100.0,
                average_price: None,
                volume: None,
                valid: true,
            },
            WidgetPoint {
                timestamp: String::new(),
                session_index: Some(150),
                price: 101.0,
                average_price: None,
                volume: None,
                valid: true,
            },
        ]);
        let out = TimelineGeometryAdapter.layout(
            &m,
            &spec(&m),
            ViewportSize {
                width: 390,
                height: 10,
            },
        );
        assert_eq!(out.segments[0].points[0].x, 0.0);
        assert!((out.segments[0].points[1].x - 150.0).abs() < f64::EPSILON);
    }

    #[test]
    fn half_day_last_minute_maps_to_right_edge() {
        let mut m = model(vec![WidgetPoint {
            timestamp: String::new(),
            session_index: Some(209),
            price: 100.0,
            average_price: None,
            volume: None,
            valid: true,
        }]);
        m.session_minutes = 210;
        let out = TimelineGeometryAdapter.layout(
            &m,
            &spec(&m),
            ViewportSize {
                width: 211,
                height: 10,
            },
        );
        assert_eq!(out.segments[0].points[0].x, 210.0);
    }

    #[test]
    fn zero_viewport_is_empty() {
        let m = model(vec![WidgetPoint {
            timestamp: String::new(),
            session_index: None,
            price: 1.0,
            average_price: None,
            volume: None,
            valid: true,
        }]);
        assert!(TimelineGeometryAdapter
            .layout(
                &m,
                &spec(&m),
                ViewportSize {
                    width: 0,
                    height: 5
                }
            )
            .segments
            .is_empty());
    }
    #[test]
    fn explicit_gap_creates_two_segments() {
        let m = model(vec![
            WidgetPoint {
                timestamp: String::new(),
                session_index: None,
                price: 1.0,
                average_price: None,
                volume: None,
                valid: true,
            },
            WidgetPoint {
                timestamp: String::new(),
                session_index: None,
                price: f64::NAN,
                average_price: None,
                volume: None,
                valid: false,
            },
            WidgetPoint {
                timestamp: String::new(),
                session_index: None,
                price: 2.0,
                average_price: None,
                volume: None,
                valid: true,
            },
        ]);
        let out = TimelineGeometryAdapter.layout(
            &m,
            &spec(&m),
            ViewportSize {
                width: 10,
                height: 5,
            },
        );
        assert_eq!(out.segments.len(), 2);
    }
    #[test]
    fn layout_is_deterministic() {
        let m = model(vec![
            WidgetPoint {
                timestamp: String::new(),
                session_index: None,
                price: 1.0,
                average_price: None,
                volume: None,
                valid: true,
            },
            WidgetPoint {
                timestamp: String::new(),
                session_index: None,
                price: 2.0,
                average_price: None,
                volume: None,
                valid: true,
            },
        ]);
        let s = spec(&m);
        let a = TimelineGeometryAdapter.layout(
            &m,
            &s,
            ViewportSize {
                width: 10,
                height: 5,
            },
        );
        let b = TimelineGeometryAdapter.layout(
            &m,
            &s,
            ViewportSize {
                width: 10,
                height: 5,
            },
        );
        assert_eq!(a, b);
    }

    // P221 — RS source-count identity: N source points survive projection as N
    // points and exactly N-1 line windows, with the final window ending on point N-1.
    #[test]
    fn map_segments_preserves_all_points_and_final_segment() {
        let n = 4usize;
        let values: Vec<(u16, f64, bool)> = (0..n as u16).map(|i| (i, i as f64, true)).collect();
        let segs = map_segments(
            &values,
            390,
            Some(NumericRange { min: 0.0, max: 3.0 }),
            ViewportSize {
                width: 260,
                height: 40,
            },
        );
        let total_points: usize = segs.iter().map(|s| s.points.len()).sum();
        let total_windows: usize = segs.iter().map(|s| s.points.len().saturating_sub(1)).sum();
        assert_eq!(
            total_points, n,
            "source point count == projected point count"
        );
        assert_eq!(
            total_windows,
            n - 1,
            "N points produce N-1 segments (windows)"
        );
        // Final segment endpoint must be point N-1 (the last source point).
        let last_seg = segs.last().unwrap();
        let last_point = last_seg.points.last().unwrap();
        let expected = map_segments(
            &values,
            390,
            Some(NumericRange { min: 0.0, max: 3.0 }),
            ViewportSize {
                width: 260,
                height: 40,
            },
        );
        let last_global = expected.last().unwrap().points.last().unwrap();
        assert_eq!(
            (last_point.x, last_point.y),
            (last_global.x, last_global.y),
            "final window endpoint equals final source point"
        );
    }

    // P221 — x-mapping uses the N-1 denominator (no off-by-one shortfall); a
    // full-session trailing point maps to the final in-bounds column (width-1),
    // matching Candle's symmetric right edge.
    #[test]
    fn map_segments_full_session_last_point_reaches_right_edge() {
        let width = 260u32;
        let session_minutes = 390u16;
        let values: Vec<(u16, f64, bool)> = vec![(0, 1.0, true), (session_minutes - 1, 2.0, true)];
        let segs = map_segments(
            &values,
            session_minutes,
            Some(NumericRange { min: 1.0, max: 2.0 }),
            ViewportSize {
                width: width as u16,
                height: 40,
            },
        );
        let pts = segs.last().unwrap().points.clone();
        assert_eq!(pts.len(), 2, "both endpoints retained");
        let first_x = pts[0].x;
        let last_x = pts[1].x;
        // first index 0 -> x = 0
        assert!((first_x - 0.0).abs() < 1e-6);
        // last index = session_minutes-1 -> x = width-1 (the last in-bounds column).
        assert!(
            (last_x - (width - 1) as f64).abs() < 1e-6,
            "last RS point reaches column width-1, got {last_x}"
        );
    }

    // P226 — map_segments emits one direction per adjacent valid pair, changing
    // at turning points, with length == points.len()-1 within the segment.
    #[test]
    fn map_segments_populates_per_pair_directions() {
        let values: Vec<(u16, f64, bool)> = vec![
            (0, 1.00, true),
            (1, 1.10, true),
            (2, 1.05, true),
            (3, 1.05, true),
            (4, 1.20, true),
        ];
        let segs = map_segments(
            &values,
            390,
            Some(NumericRange { min: 1.0, max: 1.2 }),
            ViewportSize {
                width: 260,
                height: 40,
            },
        );
        assert_eq!(segs.len(), 1, "contiguous run is a single segment");
        let seg = &segs[0];
        assert_eq!(seg.points.len(), 5);
        assert_eq!(seg.trend.len(), 4);
        use crate::tui::presentation::timeline::TrendDirection::{Down, Flat, Up};
        assert_eq!(
            seg.trend,
            vec![Up, Down, Flat, Up],
            "directions change at turning points"
        );
    }
}
