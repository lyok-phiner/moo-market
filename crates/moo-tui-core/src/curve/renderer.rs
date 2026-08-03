//! RS1m Curve Visualization — Phase CV4.
//!
//! Unicode polyline renderer. Consumes ScreenSeries only.
//! Produces character buffers for terminal output.

use std::fmt;

use crate::curve::sampler::{ScreenPoint, ScreenSeries};

/// A single rendered row as a string.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderRow(pub String);

impl fmt::Display for RenderRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Complete rendered output as a vector of rows.
#[derive(Debug, Clone, PartialEq)]
pub struct UnicodeBuffer {
    pub rows: Vec<RenderRow>,
    pub width: u16,
    pub height: u16,
}

const FULL: char = '█';

/// Unicode polyline renderer. Consumes ScreenSeries only.
/// No provider, viewport, sampler, or store access.
#[derive(Debug, Clone, Copy)]
pub struct UnicodeRenderer;

impl UnicodeRenderer {
    /// Render a ScreenSeries into a character buffer with given height.
    pub fn render(&self, series: &ScreenSeries, height: u16) -> UnicodeBuffer {
        if height == 0 || series.points.is_empty() {
            return UnicodeBuffer {
                rows: Vec::new(),
                width: series.width,
                height,
            };
        }

        let width = series.width.max(1);
        let mut canvas: Vec<Vec<char>> = vec![vec![' '; width as usize]; height as usize];

        // Draw points
        for pt in &series.points {
            if let Some(y) = pt.y {
                let col = pt.x as usize;
                if col >= width as usize {
                    continue;
                }
                let row = ((1.0 - y.0) * (height - 1) as f64).round() as usize;
                let row = row.min(height as usize - 1);
                canvas[row][col] = FULL;
            }
        }

        // Draw line segments between consecutive valid points
        // Only connect points that are adjacent (X distance == 1) to avoid drawing across gaps
        let valid: Vec<&ScreenPoint> = series.points.iter().filter(|p| p.y.is_some()).collect();
        for window in valid.windows(2) {
            let p0 = window[0];
            let p1 = window[1];
            let x0 = p0.x as usize;
            if (p1.x as i32 - p0.x as i32).abs() > 1 {
                continue;
            } // gap: don't interpolate across missing points
            let x1 = p1.x as usize;
            let y0 = ((1.0 - p0.y.unwrap().0) * (height - 1) as f64).round() as usize;
            let y1 = ((1.0 - p1.y.unwrap().0) * (height - 1) as f64).round() as usize;
            let y0 = y0.min(height as usize - 1);
            let y1 = y1.min(height as usize - 1);

            if x0 == x1 {
                continue;
            }

            let dx = x1 as i32 - x0 as i32;
            let dy = y1 as i32 - y0 as i32;
            let steps = dx.abs().max(dy.abs()).max(1);

            for step in 1..steps {
                let t = step as f64 / steps as f64;
                let x = (x0 as f64 + (x1 as f64 - x0 as f64) * t).round() as usize;
                let y = (y0 as f64 + (y1 as f64 - y0 as f64) * t).round() as usize;
                let x = x.min(width as usize - 1);
                let y = y.min(height as usize - 1);

                if canvas[y][x] == ' ' {
                    canvas[y][x] = '·';
                }
            }
        }

        let rows: Vec<RenderRow> = canvas
            .into_iter()
            .map(|row| RenderRow(row.into_iter().collect()))
            .collect();

        UnicodeBuffer {
            rows,
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::sampler::Sampler;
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

    fn screen(pts: Vec<CurvePoint>, width: u16) -> ScreenSeries {
        let c = curve(pts);
        let v = Viewport::auto().map(&c);
        Sampler.sample(&v, width)
    }

    #[test]
    fn zero_height_returns_empty() {
        let s = screen(vec![pt(0, Some(1.0))], 10);
        let buf = UnicodeRenderer.render(&s, 0);
        assert!(buf.rows.is_empty());
    }

    #[test]
    fn empty_series_returns_empty() {
        let s = screen(vec![], 10);
        let buf = UnicodeRenderer.render(&s, 5);
        assert!(buf.rows.is_empty());
    }

    #[test]
    fn single_point_renders() {
        let s = screen(vec![pt(0, Some(0.5))], 1);
        let buf = UnicodeRenderer.render(&s, 5);
        // With fixed/auto scale, the point renders somewhere
        let has_block = buf.rows.iter().any(|r| r.0.contains(FULL));
        assert!(has_block);
        assert_eq!(buf.height, 5);
    }

    #[test]
    fn line_connects_two_points() {
        let s = screen(vec![pt(0, Some(0.0)), pt(1, Some(1.0))], 2);
        let buf = UnicodeRenderer.render(&s, 5);
        // Should have content in multiple rows (interpolation dots)
        let has_dots = buf.rows.iter().any(|r| r.0.contains('·'));
        assert!(has_dots);
    }

    #[test]
    fn missing_point_creates_gap() {
        let s = screen(vec![pt(0, Some(0.0)), pt(1, None), pt(2, Some(1.0))], 3);
        eprintln!("Screen points: {:?}", s.points);
        let buf = UnicodeRenderer.render(&s, 5);
        eprintln!("Rows:");
        for (i, r) in buf.rows.iter().enumerate() {
            eprintln!("  {i}: '{}'", r.0);
        }
        assert!(buf.rows.iter().all(|r| r.0.chars().nth(1) == Some(' ')));
    }

    #[test]
    fn buffer_dimensions_match_input() {
        let s = screen(vec![pt(0, Some(0.5))], 5);
        let buf = UnicodeRenderer.render(&s, 3);
        assert_eq!(buf.width, 5);
        assert_eq!(buf.height, 3);
    }

    #[test]
    fn deterministic_output() {
        let s = screen(
            vec![pt(0, Some(0.0)), pt(1, Some(0.5)), pt(2, Some(1.0))],
            3,
        );
        let a = UnicodeRenderer.render(&s, 5);
        let b = UnicodeRenderer.render(&s, 5);
        assert_eq!(a, b);
    }
}
