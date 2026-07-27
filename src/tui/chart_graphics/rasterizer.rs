//! Pixel chart rasterizer.
//!
//! Renders a 390-point intraday series into an RGBA pixel buffer.
//! No terminal, IPC, or Ratatui knowledge.

use image::{Rgba, RgbaImage};
use std::time::Instant;

use super::palette::ChartTheme;

/// A single point from the intraday series for rasterization.
#[derive(Debug, Clone, Copy)]
pub struct ChartPixelPoint {
    /// Market timestamp in milliseconds (for x-axis ordering).
    pub timestamp_ms: i64,
    /// Price value.
    pub price: f64,
}

/// Request to rasterize a chart.
#[derive(Debug, Clone)]
pub struct ChartRasterRequest<'a> {
    pub points: &'a [ChartPixelPoint],
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub previous_close: Option<f64>,
    pub theme: &'a ChartTheme,
}

/// Result of a rasterization.
#[derive(Debug, Clone)]
pub struct RenderedChartImage {
    pub rgba: RgbaImage,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub raster_elapsed_ms: u64,
    pub point_count: usize,
}

/// Rasterize the chart into an RGBA image.
pub fn rasterize_chart(request: &ChartRasterRequest) -> RenderedChartImage {
    let start = Instant::now();
    let w = request.pixel_width.max(2);
    let h = request.pixel_height.max(2);
    let mut img = RgbaImage::from_pixel(w, h, request.theme.background);

    let count = rasterize_impl(&mut img, request);

    RenderedChartImage {
        rgba: img,
        pixel_width: w,
        pixel_height: h,
        raster_elapsed_ms: start.elapsed().as_micros() as u64,
        point_count: count,
    }
}

fn rasterize_impl(img: &mut RgbaImage, request: &ChartRasterRequest) -> usize {
    let w = img.width() as f64;
    let h = img.height() as f64;

    // Filter valid points
    let valid: Vec<f64> = request
        .points
        .iter()
        .filter(|p| p.price.is_finite() && p.price > 0.0)
        .map(|p| p.price)
        .collect();

    if valid.is_empty() {
        return 0;
    }

    // Compute price range with padding
    let min_price = valid.iter().cloned().fold(f64::INFINITY, f64::min);
    let max_price = valid.iter().cloned().fold(f64::NEG_INFINITY, f64::max);

    // Include previous_close in range
    let mut y_min = min_price;
    let mut y_max = max_price;
    if let Some(pc) = request.previous_close {
        if pc.is_finite() && pc > 0.0 {
            y_min = y_min.min(pc);
            y_max = y_max.max(pc);
        }
    }

    // Add 5% padding
    let range = (y_max - y_min).max(y_max * 0.001);
    let pad = range * 0.05;
    y_min -= pad;
    y_max += pad;

    if (y_max - y_min).abs() < f64::EPSILON {
        y_min -= 1.0;
        y_max += 1.0;
    }

    let data_points = valid.len();
    if data_points < 2 {
        // Single point or less: draw a marker
        if data_points == 1 {
            let x = w / 2.0;
            let y = h - ((valid[0] - y_min) / (y_max - y_min) * (h - 4.0)).round() - 2.0;
            draw_marker(img, x as i32, y as i32, request.theme.marker);
        }
        return data_points;
    }

    // Draw grid lines (subtle horizontal)
    for gy in (0..(h as u32)).step_by((h as u32 / 5).max(1) as usize) {
        for gx in 0..w as u32 {
            let px = img.get_pixel(gx, gy);
            let blended = blend_pixel(*px, request.theme.grid_line);
            img.put_pixel(gx, gy, blended);
        }
    }

    // Map points to pixel coordinates
    let point_count = request.points.len();
    let coords: Vec<(f64, f64)> = request
        .points
        .iter()
        .filter(|p| p.price.is_finite() && p.price > 0.0)
        .enumerate()
        .map(|(i, p)| {
            let x = if point_count > 1 {
                i as f64 / (point_count - 1) as f64 * (w - 4.0) + 2.0
            } else {
                w / 2.0
            };
            let y = h - ((p.price - y_min) / (y_max - y_min) * (h - 4.0)).round() - 2.0;
            (x, y)
        })
        .collect();

    // Draw previous close line
    if let Some(pc) = request.previous_close {
        if pc.is_finite() && pc > 0.0 {
            let y = h - ((pc - y_min) / (y_max - y_min) * (h - 4.0)).round() - 2.0;
            if y.is_finite() {
                let y_i = y as i32;
                for x in 2..(w as i32 - 2) {
                    for dy in -1..=1 {
                        let py = y_i.saturating_add(dy);
                        if py >= 0 && py < h as i32 {
                            let px = img.get_pixel(x as u32, py as u32);
                            let blended = blend_pixel(*px, request.theme.previous_close);
                            img.put_pixel(x as u32, py as u32, blended);
                        }
                    }
                }
            }
        }
    }

    // Draw anti-aliased polyline
    for i in 1..coords.len() {
        let (x0, y0) = coords[i - 1];
        let (x1, y1) = coords[i];
        draw_line(img, x0, y0, x1, y1, request.theme.curve);
    }

    // Draw latest-price marker
    if let Some(&(lx, ly)) = coords.last() {
        draw_marker(img, lx as i32, ly as i32, request.theme.marker);
    }

    data_points
}

fn draw_line(img: &mut RgbaImage, x0: f64, y0: f64, x1: f64, y1: f64, color: Rgba<u8>) {
    // Clamp coordinates to safe range to prevent i32 overflow
    let clamp = |v: f64| v.clamp(-1e6f64, 1e6f64);
    let x0 = clamp(x0);
    let y0 = clamp(y0);
    let x1 = clamp(x1);
    let y1 = clamp(y1);

    if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
        return;
    }

    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut x = x0.round() as i32;
    let mut y = y0.round() as i32;
    let x_end = x1.round() as i32;
    let y_end = y1.round() as i32;

    // Bound the loop defensively. Floating-point Bresenham arithmetic must
    // never be able to stall the graphics worker indefinitely.
    let max_steps = (img.width() as usize)
        .saturating_add(img.height() as usize)
        .saturating_mul(4)
        .max(1);
    for _ in 0..max_steps {
        if x >= 0 && x < img.width() as i32 && y >= 0 && y < img.height() as i32 {
            let px = img.get_pixel(x as u32, y as u32);
            let blended = blend_pixel(*px, color);
            img.put_pixel(x as u32, y as u32, blended);
        }
        if x == x_end && y == y_end {
            break;
        }
        let e2 = 2.0 * err;
        if e2 >= dy {
            err += dy;
            x = x.saturating_add(sx);
        }
        if e2 <= dx {
            err += dx;
            y = y.saturating_add(sy);
        }
    }
}

fn draw_marker(img: &mut RgbaImage, cx: i32, cy: i32, color: Rgba<u8>) {
    for dy in -2..=2 {
        for dx in -2..=2 {
            if dx * dx + dy * dy <= 4 {
                let px = cx.saturating_add(dx);
                let py = cy.saturating_add(dy);
                if px >= 0 && px < img.width() as i32 && py >= 0 && py < img.height() as i32 {
                    img.put_pixel(px as u32, py as u32, color);
                }
            }
        }
    }
}

fn blend_pixel(bg: Rgba<u8>, fg: Rgba<u8>) -> Rgba<u8> {
    if fg[3] == 255 {
        return fg;
    }
    let a = fg[3] as u16;
    let inv_a = 255u16 - a;
    Rgba([
        ((fg[0] as u16 * a + bg[0] as u16 * inv_a) / 255) as u8,
        ((fg[1] as u16 * a + bg[1] as u16 * inv_a) / 255) as u8,
        ((fg[2] as u16 * a + bg[2] as u16 * inv_a) / 255) as u8,
        bg[3],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::chart_graphics::palette::ChartTheme;

    fn sample_points(count: usize) -> Vec<ChartPixelPoint> {
        let mut pts = Vec::with_capacity(count);
        for i in 0..count {
            pts.push(ChartPixelPoint {
                timestamp_ms: 1000 + i as i64 * 60000,
                price: 150.0 + (i as f64 * 0.1).sin() * 5.0,
            });
        }
        pts
    }

    #[test]
    fn raster_creates_correct_size() {
        let pts = sample_points(10);
        let req = ChartRasterRequest {
            points: &pts,
            pixel_width: 200,
            pixel_height: 100,
            previous_close: Some(150.0),
            theme: &ChartTheme::dark(),
        };
        let result = rasterize_chart(&req);
        assert_eq!(result.pixel_width, 200);
        assert_eq!(result.pixel_height, 100);
        assert_eq!(result.rgba.width(), 200);
        assert_eq!(result.rgba.height(), 100);
    }

    #[test]
    fn raster_zero_points() {
        let req = ChartRasterRequest {
            points: &[],
            pixel_width: 100,
            pixel_height: 50,
            previous_close: None,
            theme: &ChartTheme::dark(),
        };
        let result = rasterize_chart(&req);
        assert_eq!(result.point_count, 0);
    }

    #[test]
    fn raster_one_point() {
        let pts = vec![ChartPixelPoint {
            timestamp_ms: 1000,
            price: 150.0,
        }];
        let req = ChartRasterRequest {
            points: &pts,
            pixel_width: 100,
            pixel_height: 50,
            previous_close: None,
            theme: &ChartTheme::dark(),
        };
        let result = rasterize_chart(&req);
        // One point should produce a marker, not a line
        assert_eq!(result.point_count, 1);
    }

    #[test]
    fn raster_two_points() {
        let pts = sample_points(2);
        let req = ChartRasterRequest {
            points: &pts,
            pixel_width: 100,
            pixel_height: 50,
            previous_close: Some(150.0),
            theme: &ChartTheme::dark(),
        };
        let result = rasterize_chart(&req);
        assert_eq!(result.point_count, 2);
    }

    #[test]
    fn pixel_differs_from_background() {
        let pts = sample_points(10);
        let req = ChartRasterRequest {
            points: &pts,
            pixel_width: 100,
            pixel_height: 50,
            previous_close: Some(150.0),
            theme: &ChartTheme::dark(),
        };
        let result = rasterize_chart(&req);
        let bg = ChartTheme::dark().background;
        let mut has_non_bg = false;
        for y in 0..result.rgba.height() {
            for x in 0..result.rgba.width() {
                if result.rgba.get_pixel(x, y) != &bg {
                    has_non_bg = true;
                    break;
                }
            }
            if has_non_bg {
                break;
            }
        }
        assert!(has_non_bg, "at least one pixel must differ from background");
    }
}
