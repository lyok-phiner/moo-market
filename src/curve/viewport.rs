//! RS1m Curve Visualization — Phase CV2.
//!
//! Viewport model: converts CurveSeries into normalized Y coordinates.
//! No RSStore, SessionCache, or Provider access. Input: CurveSeries only.

use crate::curve::model::CurveSeries;

/// Scale mode for the Y-axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScaleMode {
    /// Auto-scale to fit data with padding.
    Auto,
    /// Fixed min/max range.
    Fixed { min: f64, max: f64 },
}

/// Normalized Y coordinate in [0.0, 1.0] where 1.0 = top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalizedY(pub f64);

/// A point with normalized Y coordinate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MappedPoint {
    pub session_index: u16,
    pub value: Option<f64>,
    pub y: Option<NormalizedY>,
}

/// Viewport result containing mapped points.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewportResult {
    pub points: Vec<MappedPoint>,
    pub scale_min: f64,
    pub scale_max: f64,
    pub has_positive: bool,
    pub has_negative: bool,
    pub has_zero: bool,
}

/// Zero-line policy: whether and where to track the zero line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZeroLinePolicy {
    /// Track zero line position.
    Track,
    /// Ignore zero line (for purely positive/negative displays).
    Ignore,
}

/// Viewport that maps CurveSeries to normalized Y coordinates.
/// Input: CurveSeries only. No provider or store access.
#[derive(Debug, Clone, Copy)]
pub struct Viewport {
    pub scale_mode: ScaleMode,
    pub top_padding: f64,
    pub bottom_padding: f64,
    pub zero_line: ZeroLinePolicy,
}

impl Viewport {
    pub fn auto() -> Self {
        Self {
            scale_mode: ScaleMode::Auto,
            top_padding: 0.05,
            bottom_padding: 0.05,
            zero_line: ZeroLinePolicy::Track,
        }
    }

    pub fn fixed(min: f64, max: f64) -> Self {
        Self {
            scale_mode: ScaleMode::Fixed { min, max },
            top_padding: 0.0,
            bottom_padding: 0.0,
            zero_line: ZeroLinePolicy::Track,
        }
    }

    /// Compute the viewport mapping for a given curve.
    pub fn map(&self, curve: &CurveSeries) -> ViewportResult {
        let (data_min, data_max) = compute_data_bounds(curve);
        let (scale_min, scale_max) = match self.scale_mode {
            ScaleMode::Auto => {
                let range = (data_max - data_min).max(1.0);
                let pad = range * self.top_padding;
                (data_min - range * self.bottom_padding, data_max + pad)
            }
            ScaleMode::Fixed { min, max } => (min, max),
        };
        let scale_range = (scale_max - scale_min).max(f64::EPSILON);

        let mut has_positive = false;
        let mut has_negative = false;
        let mut has_zero = false;

        let points: Vec<MappedPoint> = curve
            .points
            .iter()
            .map(|pt| {
                let mapped = pt.value.map(|v| {
                    if v > 0.0 {
                        has_positive = true;
                    }
                    if v < 0.0 {
                        has_negative = true;
                    }
                    if v == 0.0 {
                        has_zero = true;
                    }
                    let normalized = ((v - scale_min) / scale_range).clamp(0.0, 1.0);
                    NormalizedY(normalized)
                });
                MappedPoint {
                    session_index: pt.session_index,
                    value: pt.value,
                    y: mapped,
                }
            })
            .collect();

        ViewportResult {
            points,
            scale_min,
            scale_max,
            has_positive,
            has_negative,
            has_zero,
        }
    }

    /// Get the zero line Y position, if tracked.
    pub fn zero_y(&self, scale_min: f64, scale_max: f64) -> Option<NormalizedY> {
        match self.zero_line {
            ZeroLinePolicy::Track => {
                let range = (scale_max - scale_min).max(f64::EPSILON);
                let y = ((0.0 - scale_min) / range).clamp(0.0, 1.0);
                Some(NormalizedY(y))
            }
            ZeroLinePolicy::Ignore => None,
        }
    }
}

fn compute_data_bounds(curve: &CurveSeries) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for pt in &curve.points {
        if let Some(v) = pt.value {
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
        }
    }
    if !min.is_finite() {
        min = 0.0;
    }
    if !max.is_finite() {
        max = 0.0;
    }
    (min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{CurveMetadata, CurvePoint, CurvePointStatus, SessionDate, SessionMinute};

    fn meta() -> CurveMetadata {
        CurveMetadata {
            symbol: "T".into(),
            benchmark: "QQQ".into(),
            session_date: SessionDate {
                year: 2024,
                month: 1,
                day: 2,
            },
            expected_points: 390,
        }
    }

    fn curve(points: Vec<CurvePoint>) -> CurveSeries {
        CurveSeries::new(meta(), points).unwrap()
    }
    fn pt(index: u16, value: Option<f64>, status: CurvePointStatus) -> CurvePoint {
        let m = SessionMinute(index);
        match value {
            Some(v) => CurvePoint::valid(index, m, v).unwrap(),
            None => CurvePoint::missing(index, m, status),
        }
    }

    #[test]
    fn auto_scale_has_padding() {
        let c = curve(vec![
            pt(0, Some(0.0), CurvePointStatus::Valid),
            pt(1, Some(1.0), CurvePointStatus::Valid),
        ]);
        let vp = Viewport::auto();
        let r = vp.map(&c);
        assert!(r.scale_min < 0.0);
        assert!(r.scale_max > 1.0);
    }

    #[test]
    fn fixed_scale_no_padding() {
        let c = curve(vec![pt(0, Some(5.0), CurvePointStatus::Valid)]);
        let vp = Viewport::fixed(0.0, 10.0);
        let r = vp.map(&c);
        assert_eq!(r.scale_min, 0.0);
        assert_eq!(r.scale_max, 10.0);
    }

    #[test]
    fn normalized_y_ranges_0_to_1() {
        let c = curve(vec![
            pt(0, Some(0.0), CurvePointStatus::Valid),
            pt(1, Some(10.0), CurvePointStatus::Valid),
        ]);
        let vp = Viewport::fixed(0.0, 10.0);
        let r = vp.map(&c);
        assert!((r.points[0].y.unwrap().0 - 0.0).abs() < 1e-6);
        assert!((r.points[1].y.unwrap().0 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn missing_points_have_no_y() {
        let c = curve(vec![
            pt(0, Some(1.0), CurvePointStatus::Valid),
            pt(1, None, CurvePointStatus::MissingTrackedBar),
        ]);
        let vp = Viewport::auto();
        let r = vp.map(&c);
        assert!(r.points[0].y.is_some());
        assert!(r.points[1].y.is_none());
    }

    #[test]
    fn zero_line_position() {
        let vp = Viewport::fixed(-5.0, 5.0);
        let z = vp.zero_y(-5.0, 5.0).unwrap();
        assert!((z.0 - 0.5).abs() < 1e-6); // zero at midpoint
    }

    #[test]
    fn flags_positive_negative_zero() {
        let c = curve(vec![
            pt(0, Some(-1.0), CurvePointStatus::Valid),
            pt(1, Some(0.0), CurvePointStatus::Valid),
            pt(2, Some(1.0), CurvePointStatus::Valid),
        ]);
        let r = Viewport::auto().map(&c);
        let _ = c;
        assert!(r.has_negative);
        assert!(r.has_zero);
        assert!(r.has_positive);
    }

    #[test]
    fn flat_line_handling() {
        let c = curve(vec![
            pt(0, Some(5.0), CurvePointStatus::Valid),
            pt(1, Some(5.0), CurvePointStatus::Valid),
        ]);
        let r = Viewport::auto().map(&c);
        // Flat line: min==max, padding extends range
        assert!(r.scale_max > r.scale_min);
        assert!(r.points[0].y.is_some());
    }

    #[test]
    fn all_missing_returns_valid_bounds() {
        let c = curve(vec![pt(0, None, CurvePointStatus::NotAvailableYet)]);
        let r = Viewport::auto().map(&c);
        assert!(r.points[0].y.is_none());
        // Auto-scale range defaults to 1.0 with padding, so min < max
        assert!(r.scale_min < r.scale_max);
    }

    #[test]
    fn deterministic_across_runs() {
        let c = curve(vec![pt(0, Some(0.5), CurvePointStatus::Valid)]);
        let v = Viewport::auto();
        assert_eq!(v.map(&c), v.map(&c));
    }
}
