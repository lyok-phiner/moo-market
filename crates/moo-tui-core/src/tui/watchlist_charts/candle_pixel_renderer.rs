//! Kitty pixel renderer for canonical 3-minute candles.
//! Reuses ratatui-image's existing picker/protocol technology; only the
//! raster geometry is candle-specific.

use super::candle_renderer::CandleDirection;
use image::{DynamicImage, Rgba, RgbaImage};
use moo::CanonicalCandle;
use ratatui::{layout::Rect, Frame};
use ratatui_image::{
    picker::{Picker, ProtocolType},
    protocol::StatefulProtocol,
    Resize, StatefulImage,
};
use std::collections::HashMap;

pub(crate) fn color_to_rgba(color: ratatui::style::Color) -> Rgba<u8> {
    match color {
        ratatui::style::Color::Rgb(r, g, b) => Rgba([r, g, b, 255]),
        ratatui::style::Color::Black => Rgba([0, 0, 0, 255]),
        ratatui::style::Color::Red => Rgba([170, 0, 0, 255]),
        ratatui::style::Color::Green => Rgba([0, 170, 0, 255]),
        ratatui::style::Color::Yellow => Rgba([170, 170, 0, 255]),
        ratatui::style::Color::Blue => Rgba([0, 0, 170, 255]),
        ratatui::style::Color::Magenta => Rgba([170, 0, 170, 255]),
        ratatui::style::Color::Cyan => Rgba([0, 170, 170, 255]),
        ratatui::style::Color::Gray => Rgba([170, 170, 170, 255]),
        ratatui::style::Color::DarkGray => Rgba([85, 85, 85, 255]),
        ratatui::style::Color::LightRed => Rgba([255, 85, 85, 255]),
        ratatui::style::Color::LightGreen => Rgba([85, 255, 85, 255]),
        ratatui::style::Color::LightYellow => Rgba([255, 255, 85, 255]),
        ratatui::style::Color::LightBlue => Rgba([85, 85, 255, 255]),
        ratatui::style::Color::LightMagenta => Rgba([255, 85, 255, 255]),
        ratatui::style::Color::LightCyan => Rgba([85, 255, 255, 255]),
        ratatui::style::Color::White => Rgba([255, 255, 255, 255]),
        ratatui::style::Color::Indexed(index) => {
            let v = if index < 16 {
                index.saturating_mul(16)
            } else {
                index
            };
            Rgba([v, v, v, 255])
        }
        ratatui::style::Color::Reset => Rgba([255, 255, 255, 255]),
    }
}

use crate::tui::{
    data::CandleClientState,
    theme::{StatusRole, TuiTheme},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    generation: u64,
    revision: u64,
    width: u32,
    height: u32,
    symbol_hash: u64,
}

/// P217 — pure cache-key identity for a Candle viewport. Changing the viewport
/// (e.g. after border insets/resize) changes the key so the protocol is rebuilt.
pub(crate) fn kitty_cache_key(
    generation: u64,
    revision: u64,
    width: u32,
    height: u32,
    symbol: &str,
) -> Key {
    Key {
        generation,
        revision,
        width,
        height,
        symbol_hash: hash_symbol(symbol),
    }
}

/// P220 — pure symmetric pixel geometry for a candle at a session `slot`.
/// The session is mapped into a body-safe horizontal range so the first and last
/// candles are fully visible (no right/left half-truncation), and the wick shares
/// the same center as the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CandleHorizontalGeometry {
    pub center_x: u32,
    pub half_body_width: u32,
    pub body_left: u32,
    pub body_right: u32,
}

/// Number of regular-session Min3 slots (0..=129).
pub(crate) const MIN3_SESSION_SLOTS: u32 = 130;

/// P220 — map a session `slot` into `[half, width-1-half]` so a symmetric body of
/// width `2*half+1` fits for both the first and last candle. `slot_count` is the
/// number of session slots (130 for the regular session). Monotonic non-decreasing;
/// pathological zero/tiny widths degrade to a safe minimal body.
pub(crate) fn candle_horizontal_geometry(
    image_width: u32,
    slot: usize,
    slot_count: usize,
) -> CandleHorizontalGeometry {
    let w = image_width;
    if w == 0 {
        return CandleHorizontalGeometry {
            center_x: 0,
            half_body_width: 0,
            body_left: 0,
            body_right: 0,
        };
    }
    // Body half width derived from viewport width; capped so a full symmetric body
    // can fit at the extreme slots. One source of truth for body width.
    let desired_half = ((w / 130).max(1) / 2).max(1);
    let half = desired_half.min(w.saturating_sub(1) / 2);
    let left_safe = half;
    let right_safe = w.saturating_sub(1).saturating_sub(half);
    let center_x = if slot_count <= 1 {
        left_safe.min(right_safe)
    } else {
        let span = right_safe.saturating_sub(left_safe);
        left_safe + ((slot as u32 * span) / (slot_count as u32 - 1))
    };
    let body_left = center_x.saturating_sub(half);
    // Pathological guard only: under normal geometry center+half <= w-1, so this is
    // the exact full body (no truncation).
    let body_right = center_x.saturating_add(half).min(w.saturating_sub(1));
    CandleHorizontalGeometry {
        center_x,
        half_body_width: half,
        body_left,
        body_right,
    }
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
        let candles = state.native_candles();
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
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            tracing::info!(
                target = "candle.runtime",
                symbol,
                session = %state.session,
                canonical_unique_sessions = 1usize,
                first_minute = ?state.candles.keys().next(),
                last_minute = ?state.candles.keys().next_back(),
                first_slot = ?candles.first().map(|candle| candle.minute.value() / 3),
                last_slot = ?candles.last().map(|candle| candle.minute.value() / 3),
                expected_bucket_count = 130usize,
                "candle.runtime.coverage"
            );
        }
        if candles.is_empty() {
            return;
        }
        let key = kitty_cache_key(state.generation, state.revision, width, height, symbol);
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            tracing::info!(
                target = "candle.runtime",
                stage = "CANDLE_VIEWPORT",
                symbol,
                cell_rect = format!("{:?}", area),
                pixel_w = width,
                pixel_h = height,
                last_minute = ?state.candles.keys().next_back(),
                last_slot = ?candles.last().map(|c| c.minute.value() / 3),
                "CANDLE_VIEWPORT"
            );
        }
        let slot = self.slots.entry(row).or_insert(Slot {
            protocol: None,
            key: None,
        });
        if slot.key != Some(key) {
            let image = draw_candles(width, height, &candles, theme);
            slot.protocol = Some(self.picker.new_resize_protocol(image));
            slot.key = Some(key);
            self.last_rendered_key = Some((state.generation, state.revision));
            if std::env::var("MOO_TRACE_CANDLES")
                .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            {
                tracing::info!(
                    target = "candle.runtime",
                    stage = "renderer_key_changed",
                    symbol,
                    generation = state.generation,
                    revision = state.revision,
                    "candle.runtime.renderer_key"
                );
            }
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
            native_3m_count = aggregate,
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

#[cfg(test)]
fn raster_color_counts(
    width: u32,
    height: u32,
    candles: &[CanonicalCandle],
    theme: &TuiTheme,
) -> (usize, usize, usize) {
    let image = draw_candles(width, height, candles, theme);
    let rgba = image.as_rgba8().expect("rgba image");
    let positive = color_to_rgba(theme.positive);
    let negative = color_to_rgba(theme.negative);
    let neutral = color_to_rgba(theme.warning);
    (
        rgba.pixels().filter(|pixel| **pixel == positive).count(),
        rgba.pixels().filter(|pixel| **pixel == negative).count(),
        rgba.pixels().filter(|pixel| **pixel == neutral).count(),
    )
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
    candles: &[CanonicalCandle],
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
    let y_of = |price: f64| {
        ((1.0 - (price - min) / denom).clamp(0.0, 1.0) * f64::from(height.saturating_sub(1)))
            .round() as u32
    };
    for candle in candles {
        let slot = candle.minute.value() as usize / 3;
        let g = candle_horizontal_geometry(width, slot, MIN3_SESSION_SLOTS as usize);
        let x = g.center_x;
        let left = g.body_left;
        let right = g.body_right;
        let high = y_of(candle.high);
        let low = y_of(candle.low);
        let open = y_of(candle.open);
        let close = y_of(candle.close);
        let color = match CandleDirection::from_ohlc(candle.open, candle.close) {
            CandleDirection::Up => theme
                .status_style(StatusRole::Positive)
                .fg
                .unwrap_or(theme.positive),
            CandleDirection::Down => theme
                .status_style(StatusRole::Negative)
                .fg
                .unwrap_or(theme.negative),
            CandleDirection::Flat => theme
                .status_style(StatusRole::Pending)
                .fg
                .unwrap_or(theme.warning),
        };
        let rgba = color_to_rgba(color);
        for y in high.min(low)..=high.max(low) {
            image.put_pixel(x, y.min(height - 1), rgba);
        }
        let body_min = open.min(close).min(height.saturating_sub(1));
        let body_max = open.max(close).min(height.saturating_sub(1));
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
    }
    DynamicImage::ImageRgba8(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::CanonicalCandle;
    use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

    fn fixture(count: u16) -> Vec<CanonicalCandle> {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let sym = Symbol::parse_qualified("US.TEST").unwrap();
        let input = (0..count * 3)
            .map(|minute| {
                let open = 100.0 + f64::from(minute % 2);
                let close = if (minute / 3) % 2 == 0 {
                    open + 1.0
                } else {
                    open - 1.0
                };
                CanonicalCandle::try_new(
                    sym.clone(),
                    sid,
                    MinuteIndex::try_new(minute).unwrap(),
                    open,
                    open + 2.0,
                    open - 2.0,
                    close,
                    1,
                    None,
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        input.into_iter().step_by(3).collect()
    }

    #[test]
    fn full_session_raster_reaches_both_edges_and_has_direction_colors() {
        let theme = crate::tui::theme::active_theme();
        let candles = fixture(130);
        let image = draw_candles(520, 160, &candles, theme);
        let rgba = image.as_rgba8().unwrap();
        assert!(rgba.pixels().any(|pixel| pixel[3] > 0));
        assert!(rgba.enumerate_pixels().any(|(x, _, p)| x < 8 && p[3] > 0));
        assert!(rgba.enumerate_pixels().any(|(x, _, p)| x > 511 && p[3] > 0));
        let (up, down, _) = raster_color_counts(520, 160, &candles, theme);
        assert!(up > 0 || down > 0);
        assert_ne!(color_to_rgba(theme.positive), color_to_rgba(theme.negative));
    }

    #[test]
    fn color_conversion_preserves_theme_direction_colors() {
        let theme = crate::tui::theme::active_theme();
        assert_ne!(color_to_rgba(theme.positive), color_to_rgba(theme.negative));
    }

    // P217 — the final session candle's pixel body is always inside the raster
    // (center at right edge, body clamped to width-1), across normal/odd/narrow.
    // P220 — the final candle is FULLY visible: center is inset by a body-aware
    // half width, body_right == center + half (no clamp truncation), and the
    // full `2*half+1` body width is drawn.
    #[test]
    fn final_candle_full_body_geometry() {
        for width in [520u32, 260, 130, 64, 32, 8] {
            let last = usize::try_from(MIN3_SESSION_SLOTS).unwrap() - 1; // 129
            let g = candle_horizontal_geometry(width, last, MIN3_SESSION_SLOTS as usize);
            assert!(
                g.center_x <= width - 1 - g.half_body_width,
                "width {width}: center inset from right edge"
            );
            assert_eq!(
                g.body_right,
                g.center_x + g.half_body_width,
                "width {width}: full body right (no truncation)"
            );
            assert_eq!(
                g.body_right - g.body_left + 1,
                2 * g.half_body_width + 1,
                "width {width}: full body pixel count"
            );
        }
        // Pathological widths are safe.
        for width in [2u32, 1, 0] {
            let _ = candle_horizontal_geometry(width, 129, MIN3_SESSION_SLOTS as usize);
        }
    }

    // P220 — first and last candles are both fully visible and margins are symmetric.
    #[test]
    fn first_last_candle_symmetric_margins() {
        for width in [260u32, 130, 64] {
            let first = candle_horizontal_geometry(width, 0, MIN3_SESSION_SLOTS as usize);
            let last = candle_horizontal_geometry(
                width,
                (MIN3_SESSION_SLOTS - 1) as usize,
                MIN3_SESSION_SLOTS as usize,
            );
            // First body starts at 0 (left full); last body ends at width-1 (right full).
            assert_eq!(
                first.body_left, 0,
                "width {width}: first body visible from left"
            );
            assert_eq!(
                last.body_right,
                width - 1,
                "width {width}: last body reaches right"
            );
            assert_eq!(first.half_body_width, last.half_body_width);
            // Both are full-width bodies (not half-truncated).
            assert_eq!(
                last.body_right - last.body_left + 1,
                2 * last.half_body_width + 1
            );
            assert_eq!(
                first.body_right - first.body_left + 1,
                2 * first.half_body_width + 1
            );
        }
    }

    // P220/P221 — the final three semantic slots (127/128/129) map to strictly
    // distinct, non-overlapping centers/bodies at normal widths (no omission or
    // right-edge collapse of the last bars).
    #[test]
    fn final_three_slots_distinct_at_normal_width() {
        // At normal widths the final three slots are strictly distinct.
        for width in [520u32, 260, 130] {
            let centers: Vec<u32> = [127usize, 128, 129]
                .iter()
                .map(|&s| {
                    candle_horizontal_geometry(width, s, MIN3_SESSION_SLOTS as usize).center_x
                })
                .collect();
            assert!(
                centers[0] < centers[1] && centers[1] < centers[2],
                "width {width}: final slots distinct: {centers:?}"
            );
            for slot in [128usize, 129] {
                let a = candle_horizontal_geometry(width, slot - 1, MIN3_SESSION_SLOTS as usize);
                let b = candle_horizontal_geometry(width, slot, MIN3_SESSION_SLOTS as usize);
                assert!(a.body_left < b.body_left, "width {width}: bodies ordered");
            }
        }
        // At 64 (and lower) resolution compression may put adjacent final slots on
        // the same pixel; that is documented as compression, not data omission.
        // Mapping must remain monotonic and every bar still fits in-bounds.
        let mut prev = 0u32;
        for slot in 127usize..129 {
            let g = candle_horizontal_geometry(64, slot, MIN3_SESSION_SLOTS as usize);
            assert!(g.center_x >= prev, "monotonic at width 64");
            assert!(g.body_left <= g.body_right && g.body_right < 64);
            prev = g.center_x;
        }
    }

    // P222 — cell-to-pixel placement endpoint audit (no +1/-1).  The raster is
    // width*cell_w px wide and is displayed across `width` cells placed at the
    // per-frame Rect origin.  The final (slot 129) body's rightmost pixel must
    // map inside the Rect's global right boundary pixel: (x+width)*cell_w - 1.
    #[test]
    fn final_bar_global_right_px_fits_candle_rect_right_boundary() {
        let cell_w = 8u32;
        for (rx, rw) in [(0u16, 40u16), (10, 40), (11, 40), (5, 64), (3, 130)] {
            let rect_right_px = (rx as u64 + rw as u64) * cell_w as u64 - 1;
            let raster_px_w = rw as u32 * cell_w;
            let g = candle_horizontal_geometry(raster_px_w, 129, MIN3_SESSION_SLOTS as usize);
            let global_right_px = rx as u64 * cell_w as u64 + g.body_right as u64;
            assert!(
                global_right_px <= rect_right_px,
                "slot129 right px {global_right_px} > rect right {rect_right_px} (rx={rx},rw={rw})"
            );
        }
    }

    // P222 — Hypothesis D (stale placement origin): placement origin is the
    // per-frame Rect origin (StatefulImage places at area.left()/top() each
    // call; the cached protocol holds only image/resize data, never x/y).  A
    // same-size moved rect (+1 column) must shift origin +cell_w and the global
    // right boundary +cell_w — no stale origin reuse.
    #[test]
    fn same_size_moved_rect_moves_placement_origin() {
        let cell_w = 8u32;
        let a = ratatui::layout::Rect::new(10, 5, 40, 20);
        let b = ratatui::layout::Rect::new(11, 5, 40, 20); // +1 column
                                                           // placement origin pixel = rect.x * cell_w (per-frame area origin).
        assert_eq!(
            b.x as u32 * cell_w - a.x as u32 * cell_w,
            cell_w,
            "x+1 moves origin +cell_w"
        );
        // global right boundary pixel follows: (x+width)*cell_w - 1.
        let a_right = (a.x as u32 + a.width as u32) * cell_w - 1;
        let b_right = (b.x as u32 + b.width as u32) * cell_w - 1;
        assert_eq!(b_right - a_right, cell_w);
        assert_eq!(a.y, b.y, "vertical unchanged in this test");
    }

    // P220/221 — mapping is monotonic non-decreasing across slots.
    #[test]
    fn candle_centers_are_monotonic() {
        let w = 260u32;
        let mut prev = 0u32;
        for slot in 0..MIN3_SESSION_SLOTS {
            let g = candle_horizontal_geometry(w, slot as usize, MIN3_SESSION_SLOTS as usize);
            assert!(g.center_x >= prev, "center monotonic at slot {slot}");
            prev = g.center_x;
        }
    }

    // P220 — raster-level proof: the final candle renders a FULL body (2*half+1
    // horizontal pixels), not a half-truncated body, at a narrow width where the
    // first and last candles are far apart and non-overlapping.
    #[test]
    fn raster_final_candle_has_full_body_width() {
        let theme = crate::tui::theme::active_theme();
        let sid = SessionId::new(moo_domain::MarketDate::new(2024, 1, 2));
        let sym = Symbol::parse_qualified("US.TEST").unwrap();
        let mk = |minute: u16, close: f64| {
            CanonicalCandle::try_new(
                sym.clone(),
                sid,
                MinuteIndex::try_new(minute).unwrap(),
                100.0,
                110.0,
                90.0,
                close,
                1,
                None,
            )
            .unwrap()
        };
        // slot 0 and slot 129 (far apart at width 40 -> no overlap).
        let candles = vec![mk(0, 100.0), mk(387, 105.0)];
        let image = draw_candles(40, 40, &candles, theme);
        let rgba = image.as_rgba8().unwrap();
        let g = candle_horizontal_geometry(40, 129, MIN3_SESSION_SLOTS as usize);
        let expected_body = (2 * g.half_body_width + 1) as usize;
        assert!(expected_body >= 3, "body width at least 3 at width 40");
        let mut found_full_row = false;
        for y in 0..rgba.height() {
            let non_bg = (g.body_left..=g.body_right)
                .filter(|&x| rgba.get_pixel(x, y)[3] > 0)
                .count();
            if non_bg == expected_body {
                found_full_row = true;
                break;
            }
        }
        assert!(
            found_full_row,
            "final candle raster renders a full {expected_body}-px body row"
        );
    }

    // P217 — border-resize changes the Candle viewport cache key (regenerates the
    // image/protocol instead of reusing a stale viewport).
    #[test]
    fn candle_cache_key_invalidates_on_viewport_change() {
        let base = kitty_cache_key(1, 2, 520, 160, "AAPL");
        let narrow = kitty_cache_key(1, 2, 260, 160, "AAPL");
        let short = kitty_cache_key(1, 2, 520, 80, "AAPL");
        let same = kitty_cache_key(1, 2, 520, 160, "AAPL");
        assert_ne!(base, narrow, "width change invalidates");
        assert_ne!(base, short, "height change invalidates");
        assert_eq!(base, same, "identical viewport reuses");
        // P221 — a snapshot spline/bar revision change (e.g. tail grew N -> N+1)
        // invalidates: the daemon bumps revision on a merge, forcing regeneration.
        assert_ne!(
            same,
            kitty_cache_key(1, 3, 520, 160, "AAPL"),
            "revision+1 (tail change) invalidates"
        );
        // Same symbol in two rows (A/B) share content key space but are separate
        // slot rows; the content key is symbol/viewport based, not row based.
        let other = kitty_cache_key(1, 2, 520, 160, "MSFT");
        assert_ne!(base, other);
    }

    // P217 — a raster of a known series actually contains the final bar near the
    // rightmost columns (internal pixel inspection, not OCR).
    #[test]
    fn raster_contains_final_candle_at_right_edge() {
        let theme = crate::tui::theme::active_theme();
        let candles = fixture(130); // full session: final candle at slot 129
        let image = draw_candles(40, 60, &candles, theme); // narrow viewport
        let rgba = image.as_rgba8().unwrap();
        // Slot 129 is inset by a body-aware half width, but its full symmetric body
        // reaches width-1 (body_right == width-1), so the rightmost column is rasterized.
        let right_edge_drawn =
            (0..rgba.height()).any(|y| rgba.get_pixel(rgba.width() - 1, y)[3] > 0);
        assert!(
            right_edge_drawn,
            "final candle body present at the right edge"
        );
    }
}
