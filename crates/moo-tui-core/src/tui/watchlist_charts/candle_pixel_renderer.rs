//! Kitty pixel renderer for canonical 3-minute candles.
//! Reuses ratatui-image's existing picker/protocol technology; only the
//! raster geometry is candle-specific.

use super::candle_renderer::CandleDirection;
use image::{DynamicImage, Rgba, RgbaImage};
use moo::{AggregatedCandle, CandleCompleteness, CandleIntervalMinutes};
use ratatui::{layout::Rect, Frame};
use ratatui_image::{
    picker::{Picker, ProtocolType},
    protocol::StatefulProtocol,
    Resize, StatefulImage,
};
use std::collections::HashMap;

use crate::tui::{
    data::CandleClientState,
    theme::{StatusRole, TuiTheme},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    generation: u64,
    revision: u64,
    width: u32,
    height: u32,
    symbol_hash: u64,
}

struct Slot {
    protocol: Option<StatefulProtocol>,
    key: Option<Key>,
}

pub(crate) struct CandleKittyPixelRenderer {
    picker: Picker,
    slots: HashMap<usize, Slot>,
    pub(crate) last_rendered_key: Option<(u64, u64)>,
}

impl CandleKittyPixelRenderer {
    pub(crate) fn from_picker(picker: Picker) -> Option<Self> {
        (picker.protocol_type() == ProtocolType::Kitty).then_some(Self {
            picker,
            slots: HashMap::new(),
            last_rendered_key: None,
        })
    }

    pub(crate) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        row: usize,
        state: Option<&CandleClientState>,
        symbol: &str,
        theme: &TuiTheme,
    ) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let width = u32::from(area.width) * u32::from(self.picker.font_size().width);
        let height = u32::from(area.height) * u32::from(self.picker.font_size().height);
        let Some(state) = state else {
            candle_trace(
                "render", symbol, None, 0, 0, "no_state", area, width, height,
            );
            return;
        };
        if !matches!(state.status, crate::tui::data::CandleClientStatus::Ready) {
            candle_trace(
                "render",
                symbol,
                Some(state),
                state.candles.len(),
                0,
                "not_ready",
                area,
                width,
                height,
            );
            return;
        }
        let Ok(candles) = state.aggregated(CandleIntervalMinutes::DEFAULT) else {
            candle_trace(
                "render",
                symbol,
                Some(state),
                state.candles.len(),
                0,
                "aggregation_error",
                area,
                width,
                height,
            );
            return;
        };
        candle_trace(
            "render",
            symbol,
            Some(state),
            state.candles.len(),
            candles.len(),
            "ready",
            area,
            width,
            height,
        );
        if candles.is_empty() {
            return;
        }
        let key = Key {
            generation: state.generation,
            revision: state.revision,
            width,
            height,
            symbol_hash: hash_symbol(symbol),
        };
        let slot = self.slots.entry(row).or_insert(Slot {
            protocol: None,
            key: None,
        });
        if slot.key != Some(key) {
            let image = draw_candles(width, height, &candles, theme);
            slot.protocol = Some(self.picker.new_resize_protocol(image));
            slot.key = Some(key);
            self.last_rendered_key = Some((state.generation, state.revision));
            candle_trace(
                "raster",
                symbol,
                Some(state),
                candles.len(),
                candles.len(),
                "protocol_created",
                area,
                width,
                height,
            );
        }
        if let Some(protocol) = slot.protocol.as_mut() {
            frame.render_stateful_widget(
                StatefulImage::new().resize(Resize::Scale(None)),
                area,
                protocol,
            );
        }
    }

    pub(crate) fn clear_invisible_rows(&mut self, visible: usize) {
        self.slots.retain(|row, _| *row < visible);
    }
}

#[allow(clippy::too_many_arguments)]
fn candle_trace(
    stage: &str,
    symbol: &str,
    state: Option<&CandleClientState>,
    canonical: usize,
    aggregate: usize,
    status: &str,
    area: Rect,
    width: u32,
    height: u32,
) {
    if std::env::var("MOO_TRACE_CANDLES")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    {
        tracing::info!(
            target = "candle.runtime",
            stage,
            symbol,
            chart_generation = state.map(|s| s.generation).unwrap_or(0),
            revision = state.map(|s| s.revision).unwrap_or(0),
            canonical_count = canonical,
            aggregated_3m_count = aggregate,
            status,
            panel_x = area.x,
            panel_y = area.y,
            panel_width = area.width,
            panel_height = area.height,
            pixel_width = width,
            pixel_height = height,
            "candle.runtime.renderer"
        );
    }
}

fn hash_symbol(symbol: &str) -> u64 {
    symbol
        .bytes()
        .fold(1469598103934665603, |h, b| h ^ u64::from(b))
        .wrapping_mul(1099511628211)
}

fn draw_candles(
    width: u32,
    height: u32,
    candles: &[AggregatedCandle],
    theme: &TuiTheme,
) -> DynamicImage {
    let mut image = RgbaImage::from_pixel(width.max(1), height.max(1), Rgba([0, 0, 0, 0]));
    let Some((mut min, mut max)) = candles
        .iter()
        .map(|c| c.low)
        .reduce(f64::min)
        .zip(candles.iter().map(|c| c.high).reduce(f64::max))
    else {
        return DynamicImage::ImageRgba8(image);
    };
    if (max - min).abs() < f64::EPSILON {
        let pad = (min.abs() * 0.01).max(0.01);
        min -= pad;
        max += pad;
    }
    let denom = (max - min).max(f64::EPSILON);
    let x_of = |bucket: u16| {
        if width <= 1 {
            0
        } else {
            ((u32::from(bucket) * (width - 1)) / 129).min(width - 1)
        }
    };
    let y_of = |price: f64| {
        ((1.0 - (price - min) / denom).clamp(0.0, 1.0) * f64::from(height.saturating_sub(1)))
            .round() as u32
    };
    for candle in candles {
        let x = x_of(candle.bucket);
        let high = y_of(candle.high);
        let low = y_of(candle.low);
        let open = y_of(candle.open);
        let close = y_of(candle.close);
        let color = match CandleDirection::from_ohlc(candle.open, candle.close) {
            CandleDirection::Up => theme
                .status_style(StatusRole::Positive)
                .fg
                .unwrap_or(ratatui::style::Color::Green),
            CandleDirection::Down => theme
                .status_style(StatusRole::Negative)
                .fg
                .unwrap_or(ratatui::style::Color::Red),
            CandleDirection::Flat => theme
                .status_style(StatusRole::Pending)
                .fg
                .unwrap_or(ratatui::style::Color::White),
        };
        let rgba = match color {
            ratatui::style::Color::Rgb(r, g, b) => Rgba([r, g, b, 255]),
            _ => Rgba([220, 220, 220, 255]),
        };
        for y in high.min(low)..=high.max(low) {
            image.put_pixel(x, y.min(height - 1), rgba);
        }
        let body_min = open.min(close).min(height.saturating_sub(1));
        let body_max = open.max(close).min(height.saturating_sub(1));
        let half = ((width / 130).max(1) / 2).max(1);
        let left = x.saturating_sub(half);
        let right = (x + half).min(width - 1);
        for y in body_min..=body_max {
            for px in left..=right {
                image.put_pixel(px, y, rgba);
            }
        }
        if body_min == body_max {
            for px in left..=right {
                image.put_pixel(px, body_min, rgba);
            }
        }
        let _ = CandleCompleteness::Complete;
    }
    DynamicImage::ImageRgba8(image)
}
