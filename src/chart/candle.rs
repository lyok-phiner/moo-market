//! Candlestick chart rendering and math helpers.
//!
//! This module contains:
//! - ChartBounds / CandleChartLayout for coordinate mapping
//! - CandlestickChart canvas program (iced canvas)
//! - SMA calculation, volume helpers, nearest-candle lookup
//! - Price/time label generation
//!
//! All functions are pure GUI-layer helpers. They do not fetch data,
//! access OpenD, or interact with the daemon.

use iced::widget::canvas::{self, Canvas};
use iced::{Pixels, Point, Rectangle, Size};

use crate::gui::{
    visible_candle_range, CandleVisibleWindow, ChartReferenceLines, GuiCandleRowView,
};

// ---------------------------------------------------------------------------
// Chart bounds
// ---------------------------------------------------------------------------

/// Price-range bounds for the candlestick chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartBounds {
    pub min_price: f64,
    pub price_range: f64,
}

/// Compute chart bounds from candle data.
pub fn compute_candle_chart_bounds(items: &[GuiCandleRowView]) -> ChartBounds {
    if items.is_empty() {
        return ChartBounds {
            min_price: 0.0,
            price_range: 100.0,
        };
    }
    let mut min_price = f64::MAX;
    let mut max_price = f64::MIN;
    for c in items {
        if let Ok(v) = c.low.parse::<f64>() {
            min_price = min_price.min(v);
        }
        if let Ok(v) = c.high.parse::<f64>() {
            max_price = max_price.max(v);
        }
        if let Ok(v) = c.open.parse::<f64>() {
            min_price = min_price.min(v);
            max_price = max_price.max(v);
        }
        if let Ok(v) = c.close.parse::<f64>() {
            min_price = min_price.min(v);
            max_price = max_price.max(v);
        }
    }
    let price_range = if (max_price - min_price).abs() < f64::EPSILON {
        if max_price == f64::MIN || max_price == f64::MAX {
            100.0
        } else {
            max_price * 0.1 + 0.01
        }
    } else {
        max_price - min_price
    };
    let padding = price_range * 0.05;
    let min_price = min_price - padding;
    let price_range = price_range + padding * 2.0;

    ChartBounds {
        min_price,
        price_range,
    }
}

/// Map a price value to y-coordinate (0 = top).
pub fn map_price_to_y(price: f64, bounds: &ChartBounds, height: f32) -> f32 {
    if bounds.price_range <= 0.0 {
        return height / 2.0;
    }
    let ratio = (price - bounds.min_price) / bounds.price_range;
    height - (ratio as f32 * height)
}

/// Map a candle index to x-coordinate.
pub fn map_index_to_x(index: usize, total: usize, width: f32) -> f32 {
    if total <= 1 {
        return width / 2.0;
    }
    let spacing = width / total as f32;
    index as f32 * spacing + spacing / 2.0
}

/// Map a canvas x-coordinate to the nearest visible candle index.
pub fn nearest_candle_index_from_x(x: f32, visible_count: usize, width: f32) -> Option<usize> {
    if visible_count == 0 || width <= 0.0 {
        return None;
    }
    if x < 0.0 || x > width {
        return None;
    }
    if visible_count == 1 {
        return Some(0);
    }
    let spacing = width / visible_count as f32;
    let index = (x / spacing).min((visible_count - 1) as f32) as usize;
    Some(index)
}

// ---------------------------------------------------------------------------
// Volume helper
// ---------------------------------------------------------------------------

/// Compute the maximum volume across all candle items.
pub fn compute_max_candle_volume(items: &[GuiCandleRowView]) -> i64 {
    let mut max_vol: i64 = 0;
    for item in items {
        if item.volume > 0 && item.volume > max_vol {
            max_vol = item.volume;
        }
    }
    max_vol
}

// ---------------------------------------------------------------------------
// SMA helper
// ---------------------------------------------------------------------------

/// Compute simple moving average points from candle close prices.
pub fn compute_sma_points(items: &[GuiCandleRowView], window: usize) -> Vec<Option<f64>> {
    if window == 0 || items.is_empty() {
        return vec![None; items.len()];
    }
    let closes: Vec<f64> = items
        .iter()
        .map(|c| c.close.parse::<f64>().unwrap_or(f64::NAN))
        .collect();
    let mut result = Vec::with_capacity(items.len());
    for i in 0..items.len() {
        if i + 1 < window {
            result.push(None);
        } else {
            let mut sum = 0.0;
            let mut count = 0;
            for close in closes.iter().take(i + 1).skip(i + 1 - window) {
                if close.is_finite() {
                    sum += close;
                    count += 1;
                }
            }
            if count > 0 {
                result.push(Some(sum / count as f64));
            } else {
                result.push(None);
            }
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Chart layout
// ---------------------------------------------------------------------------

/// Chart layout regions for axis labels.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct CandleChartLayout {
    pub price_region_x: f32,
    pub price_region_y: f32,
    pub price_region_w: f32,
    pub price_region_h: f32,
    pub volume_region_x: f32,
    pub volume_region_y: f32,
    pub volume_region_w: f32,
    pub volume_region_h: f32,
    pub time_axis_h: f32,
    pub price_axis_w: f32,
}

/// Compute chart layout regions from canvas bounds.
pub fn compute_candle_chart_layout(bounds: Rectangle) -> CandleChartLayout {
    let price_axis_w = 55.0;
    let time_axis_h = 20.0;
    let draw_w = (bounds.width - price_axis_w).max(1.0);
    let draw_h = (bounds.height - time_axis_h).max(1.0);
    let price_h = draw_h * 0.75;
    let vol_h = draw_h - price_h;
    CandleChartLayout {
        price_region_x: 0.0,
        price_region_y: 0.0,
        price_region_w: draw_w,
        price_region_h: price_h,
        volume_region_x: 0.0,
        volume_region_y: price_h,
        volume_region_w: draw_w,
        volume_region_h: vol_h,
        time_axis_h,
        price_axis_w,
    }
}

// ---------------------------------------------------------------------------
// Axis label helpers
// ---------------------------------------------------------------------------

/// Generate price axis labels from chart bounds.
pub fn generate_price_labels(bounds: &ChartBounds, count: usize) -> Vec<String> {
    if count == 0 || bounds.price_range <= 0.0 {
        return vec!["---".to_string()];
    }
    let mut labels = Vec::with_capacity(count);
    for i in 0..count {
        let ratio = i as f64 / (count - 1).max(1) as f64;
        let price = bounds.min_price + bounds.price_range * (1.0 - ratio);
        labels.push(format!("{:.2}", price));
    }
    labels
}

/// Generate time axis labels from visible candle slice.
pub fn generate_time_labels(visible: &[GuiCandleRowView]) -> Vec<(usize, String)> {
    if visible.is_empty() {
        return vec![];
    }
    let mut labels = Vec::new();
    labels.push((0, visible[0].time.clone()));
    if visible.len() > 2 {
        let mid = visible.len() / 2;
        labels.push((mid, visible[mid].time.clone()));
    }
    if visible.len() > 1 {
        let last = visible.len() - 1;
        labels.push((last, visible[last].time.clone()));
    }
    labels
}

// ---------------------------------------------------------------------------
// Overlay enum
// ---------------------------------------------------------------------------

/// Candlestick chart overlay indicator selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandleOverlay {
    None,
    Sma5,
    Sma10,
}

// ---------------------------------------------------------------------------
// Canvas program
// ---------------------------------------------------------------------------

/// The iced canvas program for drawing candlesticks.
pub struct CandlestickChart<Message> {
    pub items: Vec<GuiCandleRowView>,
    pub overlay: CandleOverlay,
    /// Callback when hovered candle index changes.
    pub on_hover: fn(Option<usize>) -> Message,
    /// Local visible-window setting (how many rows to show).
    pub visible_window: CandleVisibleWindow,
    /// Reference price lines to draw (last price, previous close).
    pub reference_lines: ChartReferenceLines,
}

impl<Message: 'static + Clone + std::fmt::Debug> canvas::Program<Message>
    for CandlestickChart<Message>
{
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let canvas::Event::Mouse(mouse_event) = event else {
            return None;
        };
        match mouse_event {
            iced::mouse::Event::CursorMoved { position } => {
                let rel_x = position.x - bounds.x;
                let w = bounds.width;
                let range = visible_candle_range(self.items.len(), self.visible_window.row_limit());
                let start = range.start;
                let visible_count = self.items.len() - start;
                if visible_count > 0 && rel_x >= 0.0 && rel_x <= w {
                    let price_w = (w - 55.0).max(1.0);
                    let idx = nearest_candle_index_from_x(rel_x, visible_count, price_w);
                    let global_idx = idx.map(|i| start + i);
                    Some(canvas::Action::publish((self.on_hover)(global_idx)))
                } else {
                    Some(canvas::Action::publish((self.on_hover)(None)))
                }
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if cursor.is_over(bounds) {
            iced::mouse::Interaction::Crosshair
        } else {
            iced::mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        use iced::Color;
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        if self.items.is_empty() {
            frame.fill_text(canvas::Text {
                content: String::from("No chart data"),
                position: Point::new(w / 2.0, h / 2.0),
                color: Color::from_rgb(0.5, 0.5, 0.5),
                size: Pixels(14.0),
                ..Default::default()
            });
            return vec![frame.into_geometry()];
        }

        let layout = compute_candle_chart_layout(bounds);
        let price_w = layout.price_region_w;
        let price_h = layout.price_region_h;
        let vol_y0 = layout.volume_region_y;
        let vol_h = layout.volume_region_h;

        let chart_bounds = compute_candle_chart_bounds(&self.items);
        let range = visible_candle_range(self.items.len(), self.visible_window.row_limit());
        let start = range.start;
        let visible = &self.items[start..];

        let max_vol = compute_max_candle_volume(&self.items);

        // Draw each candle
        for (i, cv) in visible.iter().enumerate() {
            let open = cv.open.parse::<f64>().unwrap_or(0.0);
            let high = cv.high.parse::<f64>().unwrap_or(0.0);
            let low = cv.low.parse::<f64>().unwrap_or(0.0);
            let close = cv.close.parse::<f64>().unwrap_or(0.0);

            let x = map_index_to_x(i, visible.len(), price_w);
            let candle_width = (price_w / visible.len() as f32).max(1.0) * 0.6;
            let half_width = (candle_width / 2.0).max(1.0);

            let y_high = map_price_to_y(high, &chart_bounds, price_h);
            let y_low = map_price_to_y(low, &chart_bounds, price_h);
            let y_open = map_price_to_y(open, &chart_bounds, price_h);
            let y_close = map_price_to_y(close, &chart_bounds, price_h);

            let color = if close >= open {
                Color::from_rgb(0.0, 0.8, 0.0)
            } else {
                Color::from_rgb(0.8, 0.0, 0.0)
            };

            let wick = canvas::Path::line(Point::new(x, y_high), Point::new(x, y_low));
            frame.stroke(
                &wick,
                canvas::Stroke::default().with_color(color).with_width(1.0),
            );

            let body_top = y_open.min(y_close);
            let body_bottom = y_open.max(y_close);
            let body_height = (body_bottom - body_top).max(1.0);
            let rect = canvas::Path::rectangle(
                Point::new(x - half_width, body_top),
                Size::new(candle_width, body_height),
            );
            frame.fill(&rect, color);

            // Volume bar
            if max_vol > 0 && cv.volume > 0 {
                let bar_height = (cv.volume as f64 / max_vol as f64) * vol_h as f64;
                let bar_top = vol_y0 + vol_h - bar_height as f32;
                let vol_rect = canvas::Path::rectangle(
                    Point::new(x - half_width, bar_top),
                    Size::new(candle_width, bar_height as f32),
                );
                frame.fill(&vol_rect, Color::from_rgb(0.3, 0.3, 0.5));
            }
        }

        // Price axis labels
        let price_labels = generate_price_labels(&chart_bounds, 5);
        let label_x = bounds.width - layout.price_axis_w + 2.0;
        for (i, label) in price_labels.iter().enumerate() {
            let ratio = i as f32 / (price_labels.len().max(2) - 1) as f32;
            let ly = price_h * ratio;
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: Point::new(label_x, ly - 5.0),
                color: Color::from_rgb(0.7, 0.7, 0.7),
                size: Pixels(9.0),
                ..Default::default()
            });
        }

        // Time axis labels
        let time_labels = generate_time_labels(visible);
        for (idx, label) in &time_labels {
            let tx = map_index_to_x(*idx, visible.len(), price_w);
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: Point::new(tx - 15.0, price_h + vol_h + 2.0),
                color: Color::from_rgb(0.7, 0.7, 0.7),
                size: Pixels(9.0),
                ..Default::default()
            });
        }

        // Volume hint
        if max_vol > 0 {
            frame.fill_text(canvas::Text {
                content: format!("Vol {}", max_vol),
                position: Point::new(2.0, vol_y0 + 2.0),
                color: Color::from_rgb(0.5, 0.5, 0.5),
                size: Pixels(9.0),
                ..Default::default()
            });
        }

        // SMA overlay
        let window = match self.overlay {
            CandleOverlay::None => 0,
            CandleOverlay::Sma5 => 5,
            CandleOverlay::Sma10 => 10,
        };
        if window > 0 {
            let sma_points = compute_sma_points(&self.items, window);
            if start < sma_points.len() {
                let visible_sma = &sma_points[start..];
                let overlay_color = Color::from_rgb(1.0, 0.6, 0.0);
                let sma_path = canvas::Path::new(|builder| {
                    let mut first = true;
                    for (i, pt) in visible_sma.iter().enumerate() {
                        if let Some(price) = pt {
                            let x = map_index_to_x(i, visible.len(), price_w);
                            let y = map_price_to_y(*price, &chart_bounds, price_h);
                            if first {
                                builder.move_to(Point::new(x, y));
                                first = false;
                            } else {
                                builder.line_to(Point::new(x, y));
                            }
                        }
                    }
                });
                frame.stroke(
                    &sma_path,
                    canvas::Stroke::default()
                        .with_color(overlay_color)
                        .with_width(1.5),
                );
            }
        }

        // Reference lines (last price, previous close).
        // Drawn AFTER candles/volume/SMA but BEFORE crosshair so the crosshair
        // remains visually dominant and is not obscured by reference lines.
        let ref_line_color = Color::from_rgba(0.6, 0.6, 0.9, 0.6);
        for (price, label) in [
            (self.reference_lines.last_price, "Last"),
            (self.reference_lines.previous_close, "Prev Close"),
        ] {
            if let Some(p) = price {
                if let Some(y) = crate::gui::reference_line_y(
                    p,
                    chart_bounds.min_price,
                    chart_bounds.price_range,
                    price_h,
                ) {
                    let line = canvas::Path::line(Point::new(0.0, y), Point::new(price_w, y));
                    frame.stroke(
                        &line,
                        canvas::Stroke::default()
                            .with_color(ref_line_color)
                            .with_width(1.0),
                    );
                    frame.fill_text(canvas::Text {
                        content: label.to_string(),
                        position: Point::new(price_w - 40.0, y - 10.0),
                        color: ref_line_color,
                        size: Pixels(10.0),
                        ..Default::default()
                    });
                }
            }
        }

        // Crosshair
        if let iced::mouse::Cursor::Available(position) = cursor {
            let range = visible_candle_range(self.items.len(), self.visible_window.row_limit());
            let start = range.start;
            let visible_count = self.items.len() - start;
            if visible_count > 0 {
                let rel_x = position.x - bounds.x;
                if rel_x >= 0.0 && rel_x <= bounds.width {
                    if let Some(vis_idx) =
                        nearest_candle_index_from_x(rel_x, visible_count, price_w)
                    {
                        let candle_idx = start + vis_idx;
                        if candle_idx < self.items.len() {
                            let cv = &self.items[candle_idx];
                            let close = cv.close.parse::<f64>().unwrap_or(0.0);
                            let x = map_index_to_x(vis_idx, visible_count, price_w);
                            let y = map_price_to_y(close, &chart_bounds, price_h);
                            let crosshair_color = Color::from_rgba(1.0, 1.0, 1.0, 0.5);

                            let vline =
                                canvas::Path::line(Point::new(x, 0.0), Point::new(x, price_h));
                            frame.stroke(
                                &vline,
                                canvas::Stroke::default()
                                    .with_color(crosshair_color)
                                    .with_width(1.0),
                            );
                            let hline =
                                canvas::Path::line(Point::new(0.0, y), Point::new(price_w, y));
                            frame.stroke(
                                &hline,
                                canvas::Stroke::default()
                                    .with_color(crosshair_color)
                                    .with_width(1.0),
                            );

                            frame.fill_text(canvas::Text {
                                content: format!("{} {}", cv.time, cv.close),
                                position: Point::new(x + 4.0, y - 12.0),
                                color: Color::from_rgb(1.0, 1.0, 1.0),
                                size: Pixels(11.0),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Render the candlestick chart as an iced canvas widget.
pub fn render_candlestick_chart_panel<Message: 'static + Clone + std::fmt::Debug>(
    items: &[GuiCandleRowView],
    overlay: CandleOverlay,
    on_hover: fn(Option<usize>) -> Message,
    visible_window: CandleVisibleWindow,
    reference_lines: ChartReferenceLines,
) -> Canvas<CandlestickChart<Message>, Message> {
    let chart = CandlestickChart {
        items: items.to_vec(),
        overlay,
        on_hover,
        visible_window,
        reference_lines,
    };
    Canvas::new(chart).width(iced::Length::Fill).height(350.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_bounds_empty_does_not_panic() {
        let bounds = compute_candle_chart_bounds(&[]);

        assert!(bounds.price_range > 0.0);
    }

    #[test]
    fn chart_bounds_includes_high_and_low() {
        let items = vec![crate::gui::GuiCandleRowView {
            time: "10:00".into(),

            open: "100.00".into(),

            high: "105.00".into(),

            low: "95.00".into(),

            close: "102.00".into(),

            volume: 1000,

            turnover_label: "".into(),
        }];

        let bounds = compute_candle_chart_bounds(&items);

        // min_price should be <= low (95 - 5% padding ≈ 90.25)

        assert!(bounds.min_price < 96.0);

        // max_price should be >= high (105 + 5% padding ≈ 110.25)

        // Price range = max_price - min_price where max_price ≈ 95 + price_range

        // After padding: min ≈ 95 - 0.5 = 94.5, range ≈ 10 + 1.0 = 11.0

        assert!(bounds.price_range > 5.0);
    }

    #[test]
    fn chart_bounds_flat_price_does_not_divide_by_zero() {
        let items = vec![crate::gui::GuiCandleRowView {
            time: "10:00".into(),

            open: "100.00".into(),

            high: "100.00".into(),

            low: "100.00".into(),

            close: "100.00".into(),

            volume: 1000,

            turnover_label: "".into(),
        }];

        let bounds = compute_candle_chart_bounds(&items);

        assert!(bounds.price_range > 0.0);

        // map_price_to_y should not panic or return NaN

        let y = map_price_to_y(100.0, &bounds, 100.0);

        assert!(y.is_finite());
    }

    #[test]
    fn chart_map_price_to_y_maps_higher_price_upward() {
        let bounds = ChartBounds {
            min_price: 90.0,

            price_range: 20.0,
        };

        // Higher price should have LOWER y (closer to top)

        let y_low = map_price_to_y(95.0, &bounds, 100.0);

        let y_high = map_price_to_y(105.0, &bounds, 100.0);

        assert!(y_high < y_low, "higher price should map to lower y");
    }

    #[test]
    fn chart_map_index_to_x_preserves_order() {
        let x0 = map_index_to_x(0, 10, 100.0);

        let x1 = map_index_to_x(1, 10, 100.0);

        let x2 = map_index_to_x(2, 10, 100.0);

        assert!(x0 < x1);

        assert!(x1 < x2);
    }

    #[test]
    fn sma_empty_input_returns_empty() {
        let result = compute_sma_points(&[], 5);

        assert!(result.is_empty());
    }

    #[test]
    fn sma_zero_window_returns_all_none() {
        let items = vec![crate::gui::GuiCandleRowView {
            time: "10:00".into(),

            open: "100".into(),

            high: "105".into(),

            low: "95".into(),

            close: "100".into(),

            volume: 1000,

            turnover_label: "".into(),
        }];

        let result = compute_sma_points(&items, 0);

        assert_eq!(result.len(), 1);

        assert!(result[0].is_none());
    }

    #[test]
    fn sma_insufficient_window_returns_none() {
        let items: Vec<_> = (0..3)
            .map(|i| crate::gui::GuiCandleRowView {
                time: format!("10:0{i}"),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: format!("{}", 100 + i),

                volume: 1000,

                turnover_label: "".into(),
            })
            .collect();

        let result = compute_sma_points(&items, 5);

        assert_eq!(result.len(), 3);

        assert!(result[0].is_none());

        assert!(result[1].is_none());

        assert!(result[2].is_none());
    }

    #[test]
    fn sma_normal_calculation() {
        let items: Vec<_> = (0..5)
            .map(|i| crate::gui::GuiCandleRowView {
                time: format!("10:0{i}"),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: format!("{}", 100 + i * 10),

                volume: 1000,

                turnover_label: "".into(),
            })
            .collect();

        let result = compute_sma_points(&items, 3);

        assert_eq!(result.len(), 5);

        assert!(result[0].is_none());

        assert!(result[1].is_none());

        // SMA at index 2 = (100 + 110 + 120) / 3 = 110

        assert_eq!(result[2], Some(110.0));

        // SMA at index 3 = (110 + 120 + 130) / 3 = 120

        assert_eq!(result[3], Some(120.0));

        // SMA at index 4 = (120 + 130 + 140) / 3 = 130

        assert_eq!(result[4], Some(130.0));
    }

    #[test]
    fn sma_handles_non_finite_close_without_panic() {
        let items = vec![
            crate::gui::GuiCandleRowView {
                time: "10:00".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "100".into(),

                volume: 1000,

                turnover_label: "".into(),
            },
            crate::gui::GuiCandleRowView {
                time: "10:01".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "not_a_number".into(),

                volume: 1000,

                turnover_label: "".into(),
            },
            crate::gui::GuiCandleRowView {
                time: "10:02".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "120".into(),

                volume: 1000,

                turnover_label: "".into(),
            },
        ];

        let result = compute_sma_points(&items, 3);

        assert_eq!(result.len(), 3);

        assert!(result[0].is_none());

        assert!(result[1].is_none());

        // SMA at index 2 = (100 + NaN + 120) / 2 = 110

        assert_eq!(result[2], Some(110.0));
    }

    #[test]
    fn max_volume_empty_returns_zero() {
        assert_eq!(compute_max_candle_volume(&[]), 0);
    }

    #[test]
    fn max_volume_returns_expected_maximum() {
        let items = vec![
            crate::gui::GuiCandleRowView {
                time: "10:00".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "102".into(),

                volume: 5000,

                turnover_label: "".into(),
            },
            crate::gui::GuiCandleRowView {
                time: "10:01".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "102".into(),

                volume: 3000,

                turnover_label: "".into(),
            },
            crate::gui::GuiCandleRowView {
                time: "10:02".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "102".into(),

                volume: 8000,

                turnover_label: "".into(),
            },
        ];

        assert_eq!(compute_max_candle_volume(&items), 8000);
    }

    #[test]
    fn max_volume_ignores_non_positive_values() {
        let items = vec![
            crate::gui::GuiCandleRowView {
                time: "10:00".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "102".into(),

                volume: -1,

                turnover_label: "".into(),
            },
            crate::gui::GuiCandleRowView {
                time: "10:01".into(),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "102".into(),

                volume: 0,

                turnover_label: "".into(),
            },
        ];

        assert_eq!(compute_max_candle_volume(&items), 0);
    }

    #[test]
    fn nearest_candle_empty_returns_none() {
        assert_eq!(nearest_candle_index_from_x(50.0, 0, 100.0), None);
    }

    #[test]
    fn nearest_candle_out_of_bounds_returns_none() {
        assert_eq!(nearest_candle_index_from_x(-1.0, 10, 100.0), None);

        assert_eq!(nearest_candle_index_from_x(101.0, 10, 100.0), None);
    }

    #[test]
    fn nearest_candle_single_returns_zero() {
        assert_eq!(nearest_candle_index_from_x(0.0, 1, 100.0), Some(0));

        assert_eq!(nearest_candle_index_from_x(50.0, 1, 100.0), Some(0));

        assert_eq!(nearest_candle_index_from_x(100.0, 1, 100.0), Some(0));
    }

    #[test]
    fn nearest_candle_zero_width_does_not_panic() {
        assert_eq!(nearest_candle_index_from_x(50.0, 10, 0.0), None);
    }

    #[test]
    fn nearest_candle_maps_increasing_x_to_increasing_index() {
        // With 10 candles in 100px width, spacing = 10px

        // x in [0,10) -> index 0, [10,20) -> index 1, etc.

        assert_eq!(nearest_candle_index_from_x(0.0, 10, 100.0), Some(0));

        assert_eq!(nearest_candle_index_from_x(5.0, 10, 100.0), Some(0));

        assert_eq!(nearest_candle_index_from_x(10.0, 10, 100.0), Some(1));

        assert_eq!(nearest_candle_index_from_x(15.0, 10, 100.0), Some(1));

        assert_eq!(nearest_candle_index_from_x(95.0, 10, 100.0), Some(9));

        assert_eq!(nearest_candle_index_from_x(100.0, 10, 100.0), Some(9));
    }

    #[test]
    fn chart_layout_returns_non_negative_regions() {
        let bounds = iced::Rectangle {
            x: 0.0,

            y: 0.0,

            width: 400.0,

            height: 300.0,
        };

        let layout = compute_candle_chart_layout(bounds);

        assert!(layout.price_region_w > 0.0);

        assert!(layout.price_region_h > 0.0);

        assert!(layout.volume_region_h >= 0.0);

        assert!(layout.price_axis_w > 0.0);

        assert!(layout.time_axis_h > 0.0);
    }

    #[test]
    fn chart_layout_tiny_bounds_does_not_panic() {
        let bounds = iced::Rectangle {
            x: 0.0,

            y: 0.0,

            width: 10.0,

            height: 10.0,
        };

        let layout = compute_candle_chart_layout(bounds);

        assert!(layout.price_region_w >= 1.0);
    }

    #[test]
    fn price_labels_handle_empty_bounds() {
        let bounds = ChartBounds {
            min_price: 0.0,

            price_range: 0.0,
        };

        let labels = generate_price_labels(&bounds, 3);

        assert!(!labels.is_empty());
    }

    #[test]
    fn price_labels_are_ordered_high_to_low() {
        let bounds = ChartBounds {
            min_price: 90.0,

            price_range: 20.0,
        };

        let labels = generate_price_labels(&bounds, 4);

        assert_eq!(labels.len(), 4);

        // Parse as f64 and check ordering

        let vals: Vec<f64> = labels
            .iter()
            .filter_map(|l| l.parse::<f64>().ok())
            .collect();

        assert_eq!(vals.len(), 4);

        assert!(vals[0] > vals[1], "first label should be highest");

        assert!(vals[1] > vals[2]);

        assert!(vals[2] > vals[3], "last label should be lowest");
    }

    #[test]
    fn time_labels_empty_returns_empty() {
        let labels = generate_time_labels(&[]);

        assert!(labels.is_empty());
    }

    #[test]
    fn time_labels_one_candle_returns_one() {
        let items = vec![crate::gui::GuiCandleRowView {
            time: "10:00".into(),

            open: "100".into(),

            high: "105".into(),

            low: "95".into(),

            close: "100".into(),

            volume: 1000,

            turnover_label: "".into(),
        }];

        let labels = generate_time_labels(&items);

        assert_eq!(labels.len(), 1);

        assert_eq!(labels[0].1, "10:00");
    }

    #[test]
    fn time_labels_multiple_candles_returns_first_mid_last() {
        let items: Vec<_> = (0..10)
            .map(|i| crate::gui::GuiCandleRowView {
                time: format!("10:0{i}"),

                open: "100".into(),

                high: "105".into(),

                low: "95".into(),

                close: "100".into(),

                volume: 1000,

                turnover_label: "".into(),
            })
            .collect();

        let labels = generate_time_labels(&items);

        assert!(labels.len() >= 3); // first, middle, last

        // First should be "10:00"

        assert_eq!(labels[0].1, "10:00");

        // Last should be "10:09"

        assert_eq!(labels[labels.len() - 1].1, "10:09");
    }

    #[test]
    fn nearest_candle_empty_visible_returns_none() {
        assert_eq!(nearest_candle_index_from_x(50.0, 0, 100.0), None);
    }

    #[test]
    fn nearest_candle_left_of_plot_returns_none() {
        assert_eq!(nearest_candle_index_from_x(-5.0, 10, 100.0), None);
    }

    #[test]
    fn nearest_candle_right_of_plot_returns_none() {
        assert_eq!(nearest_candle_index_from_x(105.0, 10, 100.0), None);
    }

    #[test]
    fn nearest_candle_first_bucket_index_0() {
        // First candle occupies [0, 10) in 10 candles over 100px
        assert_eq!(nearest_candle_index_from_x(0.0, 10, 100.0), Some(0));
        assert_eq!(nearest_candle_index_from_x(5.0, 10, 100.0), Some(0));
        assert_eq!(nearest_candle_index_from_x(9.999, 10, 100.0), Some(0));
    }

    #[test]
    fn nearest_candle_last_bucket_last_index() {
        // Last candle occupies [90, 100]
        assert_eq!(nearest_candle_index_from_x(90.0, 10, 100.0), Some(9));
        assert_eq!(nearest_candle_index_from_x(95.0, 10, 100.0), Some(9));
        assert_eq!(nearest_candle_index_from_x(100.0, 10, 100.0), Some(9));
    }
}
