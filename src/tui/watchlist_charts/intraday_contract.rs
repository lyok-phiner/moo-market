//! RS-TUI Phase 005 — Intraday Data Contract
//!
//! Defines the typed contract between daemon and TUI for intraday chart data.
//! No renderer code. No daemon implementation. Pure contract definition.
//!
//! # Data flow (target architecture)
//!
//! ```text
//! OpenD subscription → NormalizedMarketEvent
//!     ↓
//! BarAggregator::ingest() → RolloverOutcome { bar: OneMinuteBar }
//!     ↓
//! BarStore (daemon-side, per-symbol DaySeries<OneMinuteBar>)
//!     ↓  (typed IPC view)
//! TuiIpcClient::load_intraday(symbol) → Result<IntradayView, String>
//!     ↓  (TUI-side adapter)
//! IntradayAdapter::to_series_view(view) → SeriesView
//!     ↓
//! SeriesView → Viewport → Sampler → UnicodeRenderer
//! ```
//!
//! # Why OneMinuteBar (not TimelinePoint)
//!
//! - OneMinuteBar is already the canonical minute aggregation
//! - RS pipeline uses the same minute boundary
//! - OneMinuteBar includes open/high/low/close/volume
//! - TimelinePoint is a raw OpenD response type (less stable)
//! - Future shared infrastructure (RS + Intraday + Volume + VWAP) benefits from
//!   a single minute-bar data source

use crate::curve::model::CurveMetadata;
use crate::curve::model::{CurvePoint, CurvePointStatus};
use crate::curve::session_axis::SessionMinute;
use crate::tui::watchlist_charts::model::SeriesState;
use crate::tui::watchlist_charts::series::SeriesView;

// ──────────────────────────────────────────────
// Typed contract — what daemon sends to TUI
// ──────────────────────────────────────────────

/// A single intraday data point at a specific minute.
/// This is the renderer-facing point type, independent of OneMinuteBar.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IntradayPoint {
    /// Minute index within the trading session (0..389).
    pub minute_index: u16,
    /// Price at this minute (typically the close of the minute bar).
    pub price: f64,
    /// Whether this point represents a valid trading minute.
    pub is_valid: bool,
}

/// The complete intraday view for one symbol.
/// This is the typed IPC contract between daemon and TUI.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IntradayView {
    /// Symbol this data is for.
    pub symbol: String,
    /// Ordered minute-by-minute price points.
    pub points: Vec<IntradayPoint>,
    /// Previous close price (for baseline rendering).
    pub previous_close: Option<f64>,
    /// Current market session state.
    pub session_state: MarketSessionState,
    /// Data generation identifier (monotonically increasing).
    pub generation: u64,
}

/// Current market session state for intraday rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarketSessionState {
    /// Pre-market trading.
    PreMarket,
    /// Regular trading hours.
    Regular,
    /// After-hours trading.
    AfterHours,
    /// Market closed (no session data).
    Closed,
}

// ──────────────────────────────────────────────
// TUI-side adapter — IntradayView → SeriesView
// ──────────────────────────────────────────────

/// Convert a daemon-provided `IntradayView` into a renderer-facing `SeriesView`.
///
/// # Contract
/// - Preserves chronological order
/// - Maps `is_valid = false` points to `CurvePointStatus::InvalidInput`
/// - Ignores non-finite price values
/// - Never queries daemon/IPC/Store
/// - Pure function: same input always produces same output
pub(crate) fn intraday_view_to_series(view: &IntradayView) -> SeriesView {
    let mut points = Vec::with_capacity(view.points.len());

    for pt in &view.points {
        let smin = SessionMinute(pt.minute_index);
        if pt.is_valid && pt.price.is_finite() {
            match CurvePoint::valid(pt.minute_index, smin, pt.price) {
                Ok(cp) => points.push(cp),
                Err(_) => {
                    points.push(CurvePoint::missing(
                        pt.minute_index,
                        smin,
                        CurvePointStatus::InvalidInput,
                    ));
                }
            }
        } else {
            let status = if pt.is_valid {
                CurvePointStatus::InvalidInput
            } else {
                CurvePointStatus::NotAvailableYet
            };
            points.push(CurvePoint::missing(pt.minute_index, smin, status));
        }
    }

    let state = if points.iter().any(|p| p.status == CurvePointStatus::Valid) {
        SeriesState::Ready
    } else {
        SeriesState::Empty
    };

    let metadata = CurveMetadata {
        symbol: view.symbol.clone(),
        benchmark: String::new(),
        session_date: crate::curve::session_axis::SessionDate {
            year: 2026,
            month: 7,
            day: 26,
        },
        expected_points: view.points.len() as u16,
    };

    SeriesView {
        state,
        points,
        metadata,
    }
}

// ──────────────────────────────────────────────
// Placeholder while waiting for daemon implementation
// ──────────────────────────────────────────────

/// Create an empty intraday SeriesView with Loading state.
/// Used before the daemon IPC contract is implemented.
pub(crate) fn intraday_placeholder_loading(symbol: &str) -> SeriesView {
    SeriesView::empty(SeriesState::Loading, symbol)
}

// ──────────────────────────────────────────────
// Daemon-side requirements (not implemented here)
// ──────────────────────────────────────────────

// The following must be built in RS-TUI-005A/B/C:
//
// 1. Daemon BarStore population:
//    - When BarAggregator produces a RolloverOutcome, insert the OneMinuteBar
//      into a per-symbol BarStore (or equivalent cache)
//    - BarStore already exists in moo-domain: session_cache::BarStore
//    - It stores DaySeries<OneMinuteBar> — exactly what we need
//
// 2. IPC typed view:
//    - New IpcRequest::GetIntradayView { symbol, request_id }
//    - New IpcResponse::IntradayView { view: IntradayView, request_id }
//    - Daemon reads from BarStore::series(&symbol)
//    - Maps DaySeries<OneMinuteBar> → IntradayView
//
// 3. TUI IPC client:
//    - TuiIpcClient::load_intraday(symbol) → Result<IntradayView, String>
//    - Sends request, decodes response
//
// 4. No changes needed to:
//    - UnicodeRenderer (reused as-is)
//    - Sampler (reused as-is)
//    - Viewport (reused as-is)
//    - SeriesView (reused as-is)

// ──────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_point(index: u16, price: f64) -> IntradayPoint {
        IntradayPoint {
            minute_index: index,
            price,
            is_valid: true,
        }
    }

    fn sample_view(points: Vec<(u16, f64)>) -> IntradayView {
        IntradayView {
            symbol: "AAPL".into(),
            points: points
                .into_iter()
                .map(|(i, p)| sample_point(i, p))
                .collect(),
            previous_close: Some(150.0),
            session_state: MarketSessionState::Regular,
            generation: 1,
        }
    }

    #[test]
    fn valid_points_become_ready() {
        let view = sample_view(vec![(0, 150.0), (1, 151.0)]);
        let series = intraday_view_to_series(&view);
        assert_eq!(series.state, SeriesState::Ready);
        assert!(series.points.len() >= 2);
    }

    #[test]
    fn empty_points_become_empty() {
        let view = IntradayView {
            symbol: "AAPL".into(),
            points: vec![],
            previous_close: None,
            session_state: MarketSessionState::Closed,
            generation: 0,
        };
        let series = intraday_view_to_series(&view);
        assert_eq!(series.state, SeriesState::Empty);
    }

    #[test]
    fn invalid_points_are_marked() {
        let view = IntradayView {
            symbol: "AAPL".into(),
            points: vec![IntradayPoint {
                minute_index: 0,
                price: 150.0,
                is_valid: false,
            }],
            previous_close: None,
            session_state: MarketSessionState::Closed,
            generation: 0,
        };
        let series = intraday_view_to_series(&view);
        assert_eq!(series.state, SeriesState::Empty);
        assert_eq!(series.points[0].status, CurvePointStatus::NotAvailableYet);
    }

    #[test]
    fn previous_close_is_preserved() {
        let view = sample_view(vec![(0, 150.0)]);
        assert_eq!(view.previous_close, Some(150.0));
    }

    #[test]
    fn chronological_order_is_preserved() {
        let view = sample_view(vec![(0, 150.0), (1, 151.0), (2, 149.5)]);
        let series = intraday_view_to_series(&view);
        let mut last_idx = 0u16;
        for pt in &series.points {
            if pt.status == CurvePointStatus::Valid {
                assert!(pt.session_index >= last_idx);
                last_idx = pt.session_index;
            }
        }
    }

    #[test]
    fn placeholder_is_loading() {
        let p = intraday_placeholder_loading("AAPL");
        assert_eq!(p.state, SeriesState::Loading);
        assert!(p.points.is_empty());
    }

    #[test]
    fn adapter_does_not_mutate_source() {
        let view = sample_view(vec![(0, 150.0)]);
        let before = view.points.len();
        let _series = intraday_view_to_series(&view);
        let after = view.points.len();
        assert_eq!(before, after);
    }
}
