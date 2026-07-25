//! RS1m Curve Visualization — Phase CV3.
//!
//! Converts ViewportResult into renderer-independent screen coordinates.
//! Down-samples from session minutes to terminal width.

use crate::curve::viewport::{MappedPoint, NormalizedY, ViewportResult};

/// A screen-space point with X and normalized Y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenPoint {
    pub session_index: u16,
    pub x: u16,
    pub y: Option<NormalizedY>,
    pub value: Option<f64>,
}

/// Complete screen-projected series.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenSeries {
    pub points: Vec<ScreenPoint>,
    pub width: u16,
    pub zero_y: Option<NormalizedY>,
}

/// Sampler that projects ViewportResult to screen coordinates.
/// Input: ViewportResult only. No provider/store access.
#[derive(Debug, Clone, Copy)]
pub struct Sampler;

impl Sampler {
    /// Project a viewport result to a screen of given width.
    /// Down-samples by selecting one representative point per screen column.
    pub fn sample(&self, viewport: &ViewportResult, screen_width: u16) -> ScreenSeries {
        if screen_width == 0 || viewport.points.is_empty() {
            return ScreenSeries {
                points: Vec::new(),
                width: screen_width,
                zero_y: None,
            };
        }

        let session_count = viewport.points.len() as u16;
        let mut points = Vec::new();

        // If screen is wider than or equal to session, map each point directly
        if screen_width >= session_count {
            for (i, pt) in viewport.points.iter().enumerate() {
                points.push(ScreenPoint {
                    session_index: pt.session_index,
                    x: i as u16,
                    y: pt.y,
                    value: pt.value,
                });
            }
        } else {
            // Down-sample: aggregate points per screen column
            let points_per_col = session_count as f64 / screen_width as f64;

            for col in 0..screen_width {
                let start_idx = (col as f64 * points_per_col).round() as usize;
                let end_idx = ((col as f64 + 1.0) * points_per_col).round() as usize;
                let end_idx = end_idx.min(viewport.points.len());

                if start_idx >= viewport.points.len() {
                    break;
                }

                // Find the most significant point in this column (prefer valid with value)
                let mut best: Option<&MappedPoint> = None;
                for pt in viewport.points[start_idx..end_idx].iter() {
                    match (best, pt.y.is_some()) {
                        (None, _) => {
                            best = Some(pt);
                        }
                        (Some(b), true) if b.y.is_none() => {
                            best = Some(pt);
                        }
                        _ => {}
                    }
                }

                if let Some(best_pt) = best {
                    points.push(ScreenPoint {
                        session_index: best_pt.session_index,
                        x: col,
                        y: best_pt.y,
                        value: best_pt.value,
                    });
                }
            }
        }

        ScreenSeries {
            points,
            width: screen_width,
            zero_y: viewport.points.iter().find_map(|_| None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::viewport::Viewport;
    use crate::curve::{
        CurveMetadata, CurvePoint, CurvePointStatus, CurveSeries, SessionDate, SessionMinute,
    };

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
    fn pt(index: u16, value: Option<f64>) -> CurvePoint {
        let m = SessionMinute(index);
        match value {
            Some(v) => CurvePoint::valid(index, m, v).unwrap(),
            None => CurvePoint::missing(index, m, CurvePointStatus::NotAvailableYet),
        }
    }

    fn viewport(pts: Vec<CurvePoint>) -> ViewportResult {
        Viewport::auto().map(&curve(pts))
    }

    #[test]
    fn full_width_no_downsample() {
        let pts: Vec<_> = (0..10).map(|i| pt(i, Some(i as f64 * 0.1))).collect();
        let v = viewport(pts);
        let s = Sampler.sample(&v, 10);
        assert_eq!(s.points.len(), 10);
    }

    #[test]
    fn wider_than_session_all_points_preserved() {
        let pts: Vec<_> = (0..5).map(|i| pt(i, Some(i as f64 * 0.1))).collect();
        let v = viewport(pts);
        let s = Sampler.sample(&v, 10);
        assert_eq!(s.points.len(), 5); // only 5 exist
    }

    #[test]
    fn down_sample_reduces_point_count() {
        let pts: Vec<_> = (0..390).map(|i| pt(i, Some(i as f64 * 0.001))).collect();
        let v = viewport(pts);
        let s = Sampler.sample(&v, 80);
        assert_eq!(s.points.len(), 80);
    }

    #[test]
    fn zero_width_returns_empty() {
        let pts = vec![pt(0, Some(1.0))];
        let v = viewport(pts);
        let s = Sampler.sample(&v, 0);
        assert!(s.points.is_empty());
    }

    #[test]
    fn screen_points_have_x_coordinates() {
        let pts: Vec<_> = (0..10).map(|i| pt(i, Some(i as f64))).collect();
        let v = viewport(pts);
        let s = Sampler.sample(&v, 5);
        for (i, sp) in s.points.iter().enumerate() {
            assert_eq!(sp.x, i as u16);
        }
    }

    #[test]
    fn missing_points_preserved_in_output() {
        let pts = vec![pt(0, Some(1.0)), pt(1, None), pt(2, Some(3.0))];
        let v = viewport(pts);
        let s = Sampler.sample(&v, 3);
        assert_eq!(s.points.len(), 3);
        assert!(s.points[0].y.is_some());
        assert!(s.points[1].y.is_none());
        assert!(s.points[2].y.is_some());
    }

    #[test]
    fn empty_input_returns_empty() {
        let pts: Vec<CurvePoint> = vec![];
        let v = viewport(pts);
        let s = Sampler.sample(&v, 80);
        assert!(s.points.is_empty());
    }

    #[test]
    fn deterministic_across_runs() {
        let pts: Vec<_> = (0..390).map(|i| pt(i, Some(i as f64 * 0.001))).collect();
        let v = viewport(pts);
        let a = Sampler.sample(&v, 60);
        let b = Sampler.sample(&v, 60);
        assert_eq!(a, b);
    }
}
