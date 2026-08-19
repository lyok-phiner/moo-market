use ratatui::{layout::Rect, Frame};

use crate::tui::{
    data::{CandleClientState, CandleClientStatus},
    theme::{StatusRole, TuiTheme},
};
use moo::{AggregatedCandle, CandleCompleteness, CandleIntervalMinutes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CandleDirection {
    Up,
    Down,
    Flat,
}

impl CandleDirection {
    pub(crate) fn from_ohlc(open: f64, close: f64) -> Self {
        if close > open {
            Self::Up
        } else if close < open {
            Self::Down
        } else {
            Self::Flat
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CandleGeometry {
    pub(crate) bucket: u16,
    pub(crate) x: f64,
    pub(crate) wick_top: f64,
    pub(crate) wick_bottom: f64,
    pub(crate) body_top: f64,
    pub(crate) body_bottom: f64,
    pub(crate) direction: CandleDirection,
    pub(crate) completeness: CandleCompleteness,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CandlePriceRange {
    pub(crate) min: f64,
    pub(crate) max: f64,
}

pub(crate) fn price_range(candles: &[AggregatedCandle]) -> Option<CandlePriceRange> {
    let min = candles.iter().map(|c| c.low).reduce(f64::min)?;
    let max = candles.iter().map(|c| c.high).reduce(f64::max)?;
    let (min, max) = if (max - min).abs() < f64::EPSILON {
        (
            min - (min.abs() * 0.01).max(0.01),
            max + (max.abs() * 0.01).max(0.01),
        )
    } else {
        (min, max)
    };
    Some(CandlePriceRange { min, max })
}

pub(crate) fn candle_geometry(
    candles: &[AggregatedCandle],
    width: u16,
    height: u16,
) -> Vec<CandleGeometry> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let Some(range) = price_range(candles) else {
        return Vec::new();
    };
    let denom = (range.max - range.min).max(f64::EPSILON);
    candles
        .iter()
        .map(|c| {
            let x = if width <= 1 {
                0.0
            } else {
                f64::from(c.bucket) * f64::from(width - 1) / 129.0
            };
            let y = |price: f64| {
                (1.0 - (price - range.min) / denom).clamp(0.0, 1.0)
                    * f64::from(height.saturating_sub(1))
            };
            CandleGeometry {
                bucket: c.bucket,
                x,
                wick_top: y(c.high),
                wick_bottom: y(c.low),
                body_top: y(c.open.max(c.close)),
                body_bottom: y(c.open.min(c.close)),
                direction: CandleDirection::from_ohlc(c.open, c.close),
                completeness: c.completeness,
            }
        })
        .collect()
}

pub(crate) fn render_candles(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    state: Option<&CandleClientState>,
) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    let Some(state) = state else {
        render_status(frame, theme, area, "loading..", StatusRole::Pending);
        return;
    };
    let status = match state.status {
        CandleClientStatus::Loading => Some(("loading..", StatusRole::Pending)),
        CandleClientStatus::Stale => Some(("stale", StatusRole::Warning)),
        CandleClientStatus::Error => Some(("error", StatusRole::Error)),
        CandleClientStatus::Ready => None,
    };
    if let Some((label, role)) = status {
        render_status(frame, theme, area, label, role);
        return;
    }
    let candles = match state.aggregated(CandleIntervalMinutes::DEFAULT) {
        Ok(v) => v,
        Err(_) => {
            render_status(frame, theme, area, "error", StatusRole::Error);
            return;
        }
    };
    if candles.is_empty() {
        render_status(frame, theme, area, "no candles", StatusRole::Warning);
        return;
    }
    let geometry = candle_geometry(&candles, area.width, area.height);
    let buffer = frame.buffer_mut();
    for g in geometry {
        let x = area.x + g.x.round().clamp(0.0, f64::from(area.width - 1)) as u16;
        let top = area.y + g.wick_top.round().clamp(0.0, f64::from(area.height - 1)) as u16;
        let bottom = area.y + g.wick_bottom.round().clamp(0.0, f64::from(area.height - 1)) as u16;
        let body_top = area.y + g.body_top.round().clamp(0.0, f64::from(area.height - 1)) as u16;
        let body_bottom =
            area.y + g.body_bottom.round().clamp(0.0, f64::from(area.height - 1)) as u16;
        let style = match g.direction {
            CandleDirection::Up => theme.status_style(StatusRole::Positive),
            CandleDirection::Down => theme.status_style(StatusRole::Negative),
            CandleDirection::Flat => theme.status_style(StatusRole::Pending),
        };
        for y in top.min(bottom)..=top.max(bottom) {
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.set_symbol("│");
                cell.set_style(style);
            }
        }
        for y in body_top.min(body_bottom)..=body_top.max(body_bottom) {
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.set_symbol("█");
                cell.set_style(style);
            }
        }
    }
}

fn render_status(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    label: &str,
    role: StatusRole,
) {
    frame.render_widget(
        ratatui::widgets::Paragraph::new(label).style(theme.status_style(role)),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::{CandleIntervalMinutes, CanonicalCandle};
    use moo_domain::{aggregate_session, MarketDate, MinuteIndex, SessionId, Symbol};

    fn candles() -> Vec<AggregatedCandle> {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let sym = Symbol::parse_qualified("US.TEST").unwrap();
        let one = |minute: u16, open: f64, high: f64, low: f64, close: f64| {
            CanonicalCandle::try_new(
                sym.clone(),
                sid,
                MinuteIndex::try_new(minute).unwrap(),
                open,
                high,
                low,
                close,
                1,
                None,
            )
            .unwrap()
        };
        aggregate_session(
            &[
                one(0, 100.0, 110.0, 90.0, 105.0),
                one(1, 105.0, 108.0, 95.0, 100.0),
                one(2, 100.0, 104.0, 96.0, 103.0),
            ],
            CandleIntervalMinutes::try_from_minutes(3).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn direction_uses_open_close() {
        assert_eq!(CandleDirection::from_ohlc(1.0, 2.0), CandleDirection::Up);
        assert_eq!(CandleDirection::from_ohlc(2.0, 1.0), CandleDirection::Down);
        assert_eq!(CandleDirection::from_ohlc(1.0, 1.0), CandleDirection::Flat);
    }
    #[test]
    fn geometry_uses_wick_extremes_and_stable_session_x() {
        let out = candle_geometry(&candles(), 130, 20);
        assert_eq!(out[0].bucket, 0);
        assert_eq!(out[0].x, 0.0);
        assert_eq!(out[0].direction, CandleDirection::Up);
        assert_eq!(out[0].wick_top, 0.0);
        assert_eq!(out[0].wick_bottom, 19.0);
    }
    #[test]
    fn flat_body_remains_visible() {
        let out = candle_geometry(&candles(), 10, 5);
        assert!(out[0].body_bottom >= out[0].body_top);
    }
    #[test]
    fn degenerate_range_is_safe() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let c = CanonicalCandle::try_new(
            Symbol::parse_qualified("US.TEST").unwrap(),
            sid,
            MinuteIndex::try_new(0).unwrap(),
            100.0,
            100.0,
            100.0,
            100.0,
            1,
            None,
        )
        .unwrap();
        let out = aggregate_session(&[c], CandleIntervalMinutes::DEFAULT).unwrap();
        assert!(!candle_geometry(&out, 10, 5).is_empty());
    }
}
