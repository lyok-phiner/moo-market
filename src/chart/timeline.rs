//! Timeline chart rendering and math helpers.
//!
//! This module contains:
//! - TimelineChartBounds / TimelineChartLayout for coordinate mapping
//! - TimelineChart canvas program (iced canvas)
//! - Nearest-timeline-point lookup
//! - Price/time label generation
//!
//! All functions are pure GUI-layer helpers. They do not fetch data,
//! access OpenD, or interact with the daemon.

use iced::widget::canvas::{self, Canvas};
use iced::{Pixels, Point, Rectangle};

use crate::gui::GuiTimelineRowView;

// ---------------------------------------------------------------------------
// Chart bounds
// ---------------------------------------------------------------------------

/// Price-range bounds for the timeline chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineChartBounds {
    pub min_price: f64,
    pub price_range: f64,
}

/// Compute timeline chart bounds from timeline items.
pub fn compute_timeline_chart_bounds(items: &[GuiTimelineRowView]) -> TimelineChartBounds {
    if items.is_empty() {
        return TimelineChartBounds {
            min_price: 0.0,
            price_range: 100.0,
        };
    }
    let mut min_price = f64::MAX;
    let mut max_price = f64::MIN;
    for item in items {
        if let Ok(v) = item.price.parse::<f64>() {
            min_price = min_price.min(v);
            max_price = max_price.max(v);
        }
    }
    if !max_price.is_finite()
        || !min_price.is_finite()
        || (max_price - min_price).abs() < f64::EPSILON
    {
        let center = if max_price.is_finite() {
            max_price
        } else {
            100.0
        };
        let range = if center > 0.0 {
            center * 0.1 + 0.01
        } else {
            100.0
        };
        return TimelineChartBounds {
            min_price: center - range / 2.0,
            price_range: range,
        };
    }
    let padding = (max_price - min_price) * 0.05;
    let min_price = min_price - padding;
    let price_range = (max_price - min_price) + padding * 2.0;
    TimelineChartBounds {
        min_price,
        price_range,
    }
}

/// Map a timeline price value to y-coordinate (0 = top).
pub fn map_timeline_price_to_y(price: f64, bounds: &TimelineChartBounds, height: f32) -> f32 {
    if bounds.price_range <= 0.0 {
        return height / 2.0;
    }
    let ratio = (price - bounds.min_price) / bounds.price_range;
    height - (ratio as f32 * height)
}

/// Map a timeline index to x-coordinate.
pub fn map_timeline_index_to_x(index: usize, len: usize, width: f32) -> f32 {
    if len <= 1 {
        return width / 2.0;
    }
    let spacing = width / (len - 1) as f32;
    index as f32 * spacing
}

// ---------------------------------------------------------------------------
// Nearest point helper
// ---------------------------------------------------------------------------

/// Map a canvas x-coordinate to the nearest visible timeline point index.
pub fn nearest_timeline_index_from_x(x: f32, visible_count: usize, width: f32) -> Option<usize> {
    if visible_count == 0 || width <= 0.0 {
        return None;
    }
    if x < 0.0 || x > width {
        return None;
    }
    if visible_count == 1 {
        return Some(0);
    }
    let spacing = width / (visible_count - 1) as f32;
    let index = (x / spacing + 0.5).min((visible_count - 1) as f32) as usize;
    Some(index)
}

// ---------------------------------------------------------------------------
// Chart layout
// ---------------------------------------------------------------------------

/// Timeline chart layout regions for axis labels.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct TimelineChartLayout {
    pub plot_w: f32,
    pub plot_h: f32,
    pub price_axis_w: f32,
    pub time_axis_h: f32,
}

/// Compute timeline chart layout regions from canvas bounds.
pub fn compute_timeline_chart_layout(bounds: Rectangle) -> TimelineChartLayout {
    let price_axis_w = 50.0;
    let time_axis_h = 18.0;
    let plot_w = (bounds.width - price_axis_w).max(1.0);
    let plot_h = (bounds.height - time_axis_h).max(1.0);
    TimelineChartLayout {
        plot_w,
        plot_h,
        price_axis_w,
        time_axis_h,
    }
}

// ---------------------------------------------------------------------------
// Axis label helpers
// ---------------------------------------------------------------------------

/// Generate timeline price axis labels.
pub fn generate_timeline_price_labels(bounds: &TimelineChartBounds, count: usize) -> Vec<String> {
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

/// Generate timeline time labels.
pub fn generate_timeline_time_labels(items: &[GuiTimelineRowView]) -> Vec<(usize, String)> {
    if items.is_empty() {
        return vec![];
    }
    let mut labels = Vec::new();
    labels.push((0, items[0].time.clone()));
    if items.len() > 2 {
        let mid = items.len() / 2;
        labels.push((mid, items[mid].time.clone()));
    }
    if items.len() > 1 {
        let last = items.len() - 1;
        labels.push((last, items[last].time.clone()));
    }
    labels
}

// ---------------------------------------------------------------------------
// Canvas program
// ---------------------------------------------------------------------------

/// The iced canvas program for drawing a timeline line chart.
pub struct TimelineChart<Message> {
    pub items: Vec<GuiTimelineRowView>,
    /// Callback when hovered timeline index changes.
    pub on_hover: fn(Option<usize>) -> Message,
}

impl<Message: 'static + Clone + std::fmt::Debug> canvas::Program<Message>
    for TimelineChart<Message>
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
                let visible_count = self.items.len();
                if visible_count > 0 && rel_x >= 0.0 && rel_x <= w {
                    let idx = super::candle::nearest_candle_index_from_x(rel_x, visible_count, w);
                    Some(canvas::Action::publish((self.on_hover)(idx)))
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
                content: String::from("No timeline chart data"),
                position: Point::new(w / 2.0, h / 2.0),
                color: Color::from_rgb(0.5, 0.5, 0.5),
                size: Pixels(14.0),
                ..Default::default()
            });
            return vec![frame.into_geometry()];
        }

        let layout = compute_timeline_chart_layout(bounds);
        let plot_w = layout.plot_w;
        let plot_h = layout.plot_h;
        let chart_bounds = compute_timeline_chart_bounds(&self.items);
        let line_color = Color::from_rgb(0.2, 0.4, 0.8);

        // Price axis labels
        let price_labels = generate_timeline_price_labels(&chart_bounds, 4);
        let label_x = bounds.width - layout.price_axis_w + 2.0;
        for (i, label) in price_labels.iter().enumerate() {
            let ratio = i as f32 / (price_labels.len().max(2) - 1) as f32;
            let ly = plot_h * ratio;
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: Point::new(label_x, ly - 5.0),
                color: Color::from_rgb(0.7, 0.7, 0.7),
                size: Pixels(9.0),
                ..Default::default()
            });
        }

        // Time axis labels
        let time_labels = generate_timeline_time_labels(&self.items);
        for (idx, label) in &time_labels {
            let tx = map_timeline_index_to_x(*idx, self.items.len(), plot_w);
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: Point::new(tx - 15.0, plot_h + 2.0),
                color: Color::from_rgb(0.7, 0.7, 0.7),
                size: Pixels(9.0),
                ..Default::default()
            });
        }

        // Price line
        let line_path = canvas::Path::new(|builder| {
            for (i, item) in self.items.iter().enumerate() {
                let price = item.price.parse::<f64>().unwrap_or(0.0);
                let x = map_timeline_index_to_x(i, self.items.len(), plot_w);
                let y = map_timeline_price_to_y(price, &chart_bounds, plot_h);
                if i == 0 {
                    builder.move_to(Point::new(x, y));
                } else {
                    builder.line_to(Point::new(x, y));
                }
            }
        });
        frame.stroke(
            &line_path,
            canvas::Stroke::default()
                .with_color(line_color)
                .with_width(2.0),
        );

        // Dots at each point
        for (i, item) in self.items.iter().enumerate() {
            let price = item.price.parse::<f64>().unwrap_or(0.0);
            let x = map_timeline_index_to_x(i, self.items.len(), plot_w);
            let y = map_timeline_price_to_y(price, &chart_bounds, plot_h);
            let dot = canvas::Path::circle(Point::new(x, y), 2.0);
            frame.fill(&dot, line_color);
        }

        // Crosshair
        if let iced::mouse::Cursor::Available(position) = cursor {
            let rel_x = position.x - bounds.x;
            if rel_x >= 0.0 && rel_x <= bounds.width {
                if let Some(idx) = nearest_timeline_index_from_x(rel_x, self.items.len(), plot_w) {
                    if idx < self.items.len() {
                        let item = &self.items[idx];
                        let price = item.price.parse::<f64>().unwrap_or(0.0);
                        let x = map_timeline_index_to_x(idx, self.items.len(), plot_w);
                        let y = map_timeline_price_to_y(price, &chart_bounds, plot_h);
                        let crosshair_color = Color::from_rgba(1.0, 1.0, 1.0, 0.5);

                        let vline = canvas::Path::line(Point::new(x, 0.0), Point::new(x, plot_h));
                        frame.stroke(
                            &vline,
                            canvas::Stroke::default()
                                .with_color(crosshair_color)
                                .with_width(1.0),
                        );
                        let hline = canvas::Path::line(Point::new(0.0, y), Point::new(plot_w, y));
                        frame.stroke(
                            &hline,
                            canvas::Stroke::default()
                                .with_color(crosshair_color)
                                .with_width(1.0),
                        );

                        frame.fill_text(canvas::Text {
                            content: format!("{} {}", item.time, item.price),
                            position: Point::new(x + 4.0, y - 12.0),
                            color: Color::from_rgb(1.0, 1.0, 1.0),
                            size: Pixels(11.0),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Render the timeline chart as an iced canvas widget.
pub fn render_timeline_chart_panel<Message: 'static + Clone + std::fmt::Debug>(
    items: &[GuiTimelineRowView],
    on_hover: fn(Option<usize>) -> Message,
) -> Canvas<TimelineChart<Message>, Message> {
    let chart = TimelineChart {
        items: items.to_vec(),
        on_hover,
    };
    Canvas::new(chart).width(iced::Length::Fill).height(250.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_chart_bounds_empty_does_not_panic() {
        let bounds = compute_timeline_chart_bounds(&[]);

        assert!(bounds.price_range > 0.0);
    }

    #[test]
    fn timeline_chart_bounds_includes_min_max() {
        let items = vec![
            crate::gui::GuiTimelineRowView {
                time: "10:00".into(),

                price: "100.00".into(),

                volume_label: "--".into(),

                avg_price_label: "--".into(),
            },
            crate::gui::GuiTimelineRowView {
                time: "10:01".into(),

                price: "110.00".into(),

                volume_label: "--".into(),

                avg_price_label: "--".into(),
            },
        ];

        let bounds = compute_timeline_chart_bounds(&items);

        assert!(bounds.min_price < 100.0);

        assert!(bounds.price_range > 5.0);
    }

    #[test]
    fn timeline_chart_bounds_flat_price_does_not_divide_by_zero() {
        let items = vec![crate::gui::GuiTimelineRowView {
            time: "10:00".into(),

            price: "100.00".into(),

            volume_label: "--".into(),

            avg_price_label: "--".into(),
        }];

        let bounds = compute_timeline_chart_bounds(&items);

        assert!(bounds.price_range > 0.0);

        let y = map_timeline_price_to_y(100.0, &bounds, 100.0);

        assert!(y.is_finite());
    }

    #[test]
    fn timeline_chart_price_to_y_maps_higher_upward() {
        let bounds = TimelineChartBounds {
            min_price: 90.0,

            price_range: 20.0,
        };

        let y_low = map_timeline_price_to_y(95.0, &bounds, 100.0);

        let y_high = map_timeline_price_to_y(105.0, &bounds, 100.0);

        assert!(y_high < y_low, "higher price should map to lower y");
    }

    #[test]
    fn timeline_chart_index_to_x_increases() {
        let x0 = map_timeline_index_to_x(0, 10, 100.0);

        let x1 = map_timeline_index_to_x(1, 10, 100.0);

        let x2 = map_timeline_index_to_x(2, 10, 100.0);

        assert!(x0 < x1);

        assert!(x1 < x2);
    }

    #[test]
    fn timeline_layout_returns_non_negative_regions() {
        let bounds = iced::Rectangle {
            x: 0.0,

            y: 0.0,

            width: 300.0,

            height: 250.0,
        };

        let layout = compute_timeline_chart_layout(bounds);

        assert!(layout.plot_w > 0.0);

        assert!(layout.plot_h > 0.0);

        assert!(layout.price_axis_w > 0.0);
    }

    #[test]
    fn timeline_layout_tiny_bounds_does_not_panic() {
        let bounds = iced::Rectangle {
            x: 0.0,

            y: 0.0,

            width: 5.0,

            height: 5.0,
        };

        let layout = compute_timeline_chart_layout(bounds);

        assert!(layout.plot_w >= 1.0);

        assert!(layout.plot_h >= 1.0);
    }

    #[test]
    fn timeline_price_labels_handle_empty_bounds() {
        let bounds = TimelineChartBounds {
            min_price: 0.0,

            price_range: 0.0,
        };

        let labels = generate_timeline_price_labels(&bounds, 3);

        assert!(!labels.is_empty());
    }

    #[test]
    fn timeline_price_labels_ordered_high_to_low() {
        let bounds = TimelineChartBounds {
            min_price: 90.0,

            price_range: 20.0,
        };

        let labels = generate_timeline_price_labels(&bounds, 4);

        assert_eq!(labels.len(), 4);

        let vals: Vec<f64> = labels
            .iter()
            .filter_map(|l| l.parse::<f64>().ok())
            .collect();

        assert_eq!(vals.len(), 4);

        assert!(vals[0] > vals[1]);

        assert!(vals[1] > vals[2]);

        assert!(vals[2] > vals[3]);
    }

    #[test]
    fn timeline_time_labels_empty() {
        let labels = generate_timeline_time_labels(&[]);

        assert!(labels.is_empty());
    }

    #[test]
    fn timeline_time_labels_one_item() {
        let items = vec![crate::gui::GuiTimelineRowView {
            time: "10:00".into(),

            price: "100".into(),

            volume_label: "--".into(),

            avg_price_label: "--".into(),
        }];

        let labels = generate_timeline_time_labels(&items);

        assert_eq!(labels.len(), 1);

        assert_eq!(labels[0].1, "10:00");
    }

    #[test]
    fn timeline_time_labels_multiple() {
        let items: Vec<_> = (0..10)
            .map(|i| crate::gui::GuiTimelineRowView {
                time: format!("10:0{i}"),

                price: "100".into(),

                volume_label: "--".into(),

                avg_price_label: "--".into(),
            })
            .collect();

        let labels = generate_timeline_time_labels(&items);

        assert!(labels.len() >= 3);

        assert_eq!(labels[0].1, "10:00");

        assert_eq!(labels[labels.len() - 1].1, "10:09");
    }

    #[test]
    fn nearest_timeline_empty_returns_none() {
        assert_eq!(nearest_timeline_index_from_x(50.0, 0, 100.0), None);
    }

    #[test]
    fn nearest_timeline_out_of_bounds() {
        assert_eq!(nearest_timeline_index_from_x(-1.0, 10, 100.0), None);

        assert_eq!(nearest_timeline_index_from_x(101.0, 10, 100.0), None);
    }

    #[test]
    fn nearest_timeline_one_point() {
        assert_eq!(nearest_timeline_index_from_x(0.0, 1, 100.0), Some(0));

        assert_eq!(nearest_timeline_index_from_x(50.0, 1, 100.0), Some(0));

        assert_eq!(nearest_timeline_index_from_x(100.0, 1, 100.0), Some(0));
    }

    #[test]
    fn nearest_timeline_zero_width_no_panic() {
        assert_eq!(nearest_timeline_index_from_x(50.0, 10, 0.0), None);
    }

    #[test]
    fn nearest_timeline_increasing_x() {
        assert_eq!(nearest_timeline_index_from_x(0.0, 10, 100.0), Some(0));

        assert_eq!(nearest_timeline_index_from_x(50.0, 10, 100.0), Some(5));

        assert_eq!(nearest_timeline_index_from_x(100.0, 10, 100.0), Some(9));
    }
}
