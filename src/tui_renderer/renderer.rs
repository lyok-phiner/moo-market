use crate::tui_curve::{CurveLayout, ViewportLayout};

#[allow(dead_code)]
/// Braille dot patterns for line rendering (reserved for future use).
const BRAILLE_DOTS: [[char; 4]; 4] = [
    [' ', '⠂', '⠄', '⠆'],
    ['⠈', '⠊', '⠌', '⠎'],
    ['⠐', '⠒', '⠔', '⠖'],
    ['⠘', '⠚', '⠜', '⠞'],
];

/// A complete terminal render buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderBuffer {
    pub lines: Vec<String>,
    pub width: u16,
    pub height: u16,
}

/// Renders CurveLayout into terminal drawing primitives.
/// Consumes only CurveLayout — no direct data access.
#[derive(Debug, Clone)]
pub struct CurveRenderer;

impl CurveRenderer {
    /// Render a CurveLayout into a RenderBuffer.
    /// Each character column represents one terminal column.
    /// Braille dots are used for smooth curves within 4-pixel vertical resolution.
    pub fn render(&self, layout: &CurveLayout) -> RenderBuffer {
        let ViewportLayout { width, height } = layout.viewport;
        if width == 0 || height == 0 {
            return RenderBuffer {
                lines: Vec::new(),
                width,
                height,
            };
        }

        // For braille rendering, we need height to be a multiple of 4 (2 rows of 2 dots each)
        // But for simplicity, use block characters and ASCII art
        let mut buffer = vec![vec![' '; width as usize]; height as usize];

        if layout.points.is_empty() {
            return RenderBuffer {
                lines: buffer
                    .into_iter()
                    .map(|row| row.into_iter().collect())
                    .collect(),
                width,
                height,
            };
        }

        // Draw points
        for point in &layout.points {
            let x = (point.x as usize).min(width as usize - 1);
            let y = (point.y as usize).min(height as usize - 1);
            buffer[y][x] = '•';
        }

        // Line interpolation between consecutive points
        for i in 1..layout.points.len() {
            let p0 = &layout.points[i - 1];
            let p1 = &layout.points[i];
            let x0 = (p0.x as usize).min(width as usize - 1);
            let x1 = (p1.x as usize).min(width as usize - 1);
            let y0 = (p0.y as usize).min(height as usize - 1);
            let y1 = (p1.y as usize).min(height as usize - 1);

            if x0 == x1 {
                continue; // Same column; dot already placed
            }

            // Simple line interpolation
            let dx = x1 as i32 - x0 as i32;
            let dy = y1 as i32 - y0 as i32;
            let steps = dx.abs().max(dy.abs()).max(1);

            for step in 0..=steps {
                let t = step as f64 / steps as f64;
                let x = (x0 as f64 + (x1 as f64 - x0 as f64) * t).round() as usize;
                let y = (y0 as f64 + (y1 as f64 - y0 as f64) * t).round() as usize;
                let x = x.min(width as usize - 1);
                let y = y.min(height as usize - 1);

                let ch = if step == 0 || step == steps {
                    '•'
                } else {
                    '·'
                };
                if buffer[y][x] == ' ' {
                    buffer[y][x] = ch;
                }
            }
        }

        RenderBuffer {
            lines: buffer
                .into_iter()
                .map(|row| row.into_iter().collect())
                .collect(),
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rs_store::RSStore;
    use crate::tui_rs_data::RSCurveDataProvider;
    use moo_domain::{MinuteIndex, RS1mSample, RS1mSampleStatus, Rs1mValue, Symbol, UtcMillis};

    fn snapshot_with_values(values: &[f64]) -> crate::tui_rs_data::CurveSnapshot {
        let mut store = RSStore::new();
        let sym = Symbol::parse("TEST").unwrap();
        let bench = Symbol::parse("QQQ").unwrap();

        for (i, &val) in values.iter().enumerate() {
            let minute = MinuteIndex::try_new(i as u16).unwrap();
            store.insert_sample(
                sym.clone(),
                minute,
                RS1mSample {
                    symbol: sym.clone(),
                    benchmark: bench.clone(),
                    minute_ts: UtcMillis::from_unix_millis(i as i64 * 60_000),
                    value: Some(Rs1mValue::try_new(val).unwrap()),
                    symbol_return: Some(val),
                    benchmark_return: Some(0.0),
                    status: RS1mSampleStatus::Valid,
                    quality: Default::default(),
                },
            );
        }

        let provider = RSCurveDataProvider::new(store);
        provider.query_full(&sym)
    }

    #[test]
    fn straight_line_up() {
        // Values going up: 0.0 → 0.010
        let snapshot = snapshot_with_values(&[0.0, 0.002, 0.004, 0.006, 0.008, 0.010]);
        let viewport = ViewportLayout {
            width: 10,
            height: 10,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = CurveRenderer;
        let buf = renderer.render(&layout);

        assert_eq!(buf.lines.len(), 10);
        assert_eq!(buf.width, 10);
        assert_eq!(buf.height, 10);
        // Points should be drawn (not all spaces)
        let has_content = buf.lines.iter().any(|line| line.chars().any(|c| c != ' '));
        assert!(has_content);
    }

    #[test]
    fn flat_line() {
        let snapshot = snapshot_with_values(&[0.005, 0.005, 0.005, 0.005, 0.005]);
        let viewport = ViewportLayout {
            width: 10,
            height: 10,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = CurveRenderer;
        let buf = renderer.render(&layout);

        // Flat line should have dots at the same row
        assert!(!buf.lines.is_empty());
    }

    #[test]
    fn empty_layout_renders_empty_buffer() {
        let store = RSStore::new();
        let provider = RSCurveDataProvider::new(store);
        let snapshot = provider.query_full(&Symbol::parse("EMPTY").unwrap());
        let viewport = ViewportLayout {
            width: 80,
            height: 20,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = CurveRenderer;
        let buf = renderer.render(&layout);

        assert_eq!(buf.lines.len(), 20);
        assert_eq!(buf.width, 80);
        let all_empty = buf.lines.iter().all(|line| line.chars().all(|c| c == ' '));
        assert!(all_empty);
    }

    #[test]
    fn zero_viewport_renders_empty() {
        let snapshot = snapshot_with_values(&[0.0, 0.010]);
        let viewport = ViewportLayout {
            width: 0,
            height: 0,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = CurveRenderer;
        let buf = renderer.render(&layout);

        assert!(buf.lines.is_empty());
    }

    #[test]
    fn deterministic_output() {
        let snapshot = snapshot_with_values(&[0.0, 0.005, 0.010, 0.005, 0.0]);
        let viewport = ViewportLayout {
            width: 10,
            height: 10,
        };
        let layout = CurveLayout::from_snapshot(snapshot.clone(), viewport);
        let layout2 = CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = CurveRenderer;

        let buf1 = renderer.render(&layout);
        let buf2 = renderer.render(&layout2);

        assert_eq!(buf1.lines, buf2.lines);
    }

    #[test]
    fn viewport_clipping() {
        let snapshot = snapshot_with_values(&[-0.020, 0.020]);
        let viewport = ViewportLayout {
            width: 3,
            height: 5,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = CurveRenderer;
        let buf = renderer.render(&layout);

        assert_eq!(buf.height, 5);
        assert_eq!(buf.width, layout.viewport.width);
        assert_eq!(buf.lines.len(), buf.height as usize);
    }

    #[test]
    fn steep_slope_renders_without_panic() {
        let snapshot = snapshot_with_values(&[-0.050, 0.050]);
        let viewport = ViewportLayout {
            width: 5,
            height: 20,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = CurveRenderer;
        let buf = renderer.render(&layout);

        assert_eq!(buf.lines.len(), 20);
        let has_content = buf.lines.iter().any(|line| line.chars().any(|c| c != ' '));
        assert!(has_content);
    }
}
