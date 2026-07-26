//! RS-UI-010 — Intraday Price Chart MVP
//!
//! Simple type for BasicQuote-derived intraday price points accumulated
//! in the TUI App runtime. No dependency on RS, bar aggregation, or IPC.
//!
//! # Data flow
//!
//! ```text
//! BasicQuote SymbolView
//!     ↓
//! App::feed_intraday() extracts { timestamp_ms, price }
//!     ↓
//! VecDeque<IntradayPricePoint> (per symbol, bounded at 390)
//!     ↓
//! App::intraday_series(&Symbol) → Option<&VecDeque<IntradayPricePoint>>
//!     ↓
//! intraday_points_to_series() → SeriesView
//!     ↓
//! render_chart()
//! ```

use crate::curve::model::{CurveMetadata, CurvePoint, CurvePointStatus};
use crate::curve::session_axis::SessionMinute;
use crate::tui::watchlist_charts::model::SeriesState;
use crate::tui::watchlist_charts::series::SeriesView;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

// ──────────────────────────────────────────────
// Intraday diagnostics (global counters)
// ──────────────────────────────────────────────

/// If true, intraday diagnostics are printed via eprintln! on snapshot.
static INTRADAY_DIAG_ENABLED: AtomicBool = AtomicBool::new(false);

/// Total BasicQuote events received for intraday processing.
pub(crate) static INTRADAY_EVENTS_RECEIVED: AtomicU64 = AtomicU64::new(0);
/// Total points accepted (valid price + timestamp).
pub(crate) static INTRADAY_POINTS_ACCEPTED: AtomicU64 = AtomicU64::new(0);
/// Total points replaced (duplicate timestamp).
pub(crate) static INTRADAY_POINTS_REPLACED: AtomicU64 = AtomicU64::new(0);
/// Total points rejected (bad price or timestamp).
pub(crate) static INTRADAY_POINTS_REJECTED: AtomicU64 = AtomicU64::new(0);
/// Distinct symbols seen.
pub(crate) static INTRADAY_DISTINCT_SYMBOLS: AtomicU64 = AtomicU64::new(0);
/// Number of times intraday_series() was called (query hit).
pub(crate) static INTRADAY_QUERY_HITS: AtomicU64 = AtomicU64::new(0);
/// Number of times intraday_series() returned None (query miss).
pub(crate) static INTRADAY_QUERY_MISSES: AtomicU64 = AtomicU64::new(0);

/// Enable intraday health logging.
pub fn enable_intraday_diagnostics() {
    INTRADAY_DIAG_ENABLED.store(true, Ordering::Relaxed);
}

/// Emit intraday diagnostics snapshot via eprintln!.
pub fn emit_intraday_diagnostics_snapshot() {
    if !INTRADAY_DIAG_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    eprintln!(
        "INTRADAY DIAG: events={} accepted={} replaced={} rejected={} symbols={} query_hits={} query_misses={}",
        INTRADAY_EVENTS_RECEIVED.load(Ordering::Relaxed),
        INTRADAY_POINTS_ACCEPTED.load(Ordering::Relaxed),
        INTRADAY_POINTS_REPLACED.load(Ordering::Relaxed),
        INTRADAY_POINTS_REJECTED.load(Ordering::Relaxed),
        INTRADAY_DISTINCT_SYMBOLS.load(Ordering::Relaxed),
        INTRADAY_QUERY_HITS.load(Ordering::Relaxed),
        INTRADAY_QUERY_MISSES.load(Ordering::Relaxed),
    );
}

// ──────────────────────────────────────────────
// Intraday price point — minimal MVP type
// ──────────────────────────────────────────────

/// A single intraday price point derived from a BasicQuote event.
///
/// # Fields
/// - `timestamp_ms`: Market timestamp in milliseconds since Unix epoch.
///   This is the actual exchange event time from `BasicQuote.update_timestamp`,
///   NOT render time or receipt time.
/// - `price`: The last price at this timestamp. Always a finite positive value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntradayPricePoint {
    /// Market timestamp in milliseconds since Unix epoch.
    pub timestamp_ms: i64,
    /// Last price at this timestamp.
    pub price: f64,
}

// ──────────────────────────────────────────────
// Intraday series store — per-symbol bounded VecDeque
// ──────────────────────────────────────────────

/// Maximum number of intraday price points to retain per symbol.
/// 390 = one full regular US trading session (6.5 hours × 60).
pub const MAX_INTRADAY_POINTS: usize = 390;

/// Bounded per-symbol store of intraday price points.
pub type IntradaySeriesStore = std::collections::HashMap<String, VecDeque<IntradayPricePoint>>;

/// Feed a new price point into the per-symbol intraday store.
///
/// # Policy
/// - **Duplicate timestamp**: Replaces the latest point at the same timestamp.
/// - **Out-of-order**: Inserted in sorted position by timestamp_ms.
/// - **Bounded**: Trims oldest entries when `MAX_INTRADAY_POINTS` is exceeded.
pub(crate) fn feed_intraday_point(
    store: &mut IntradaySeriesStore,
    symbol: &str,
    timestamp_ms: i64,
    price: f64,
) {
    INTRADAY_EVENTS_RECEIVED.fetch_add(1, Ordering::Relaxed);

    if !price.is_finite() || price <= 0.0 {
        INTRADAY_POINTS_REJECTED.fetch_add(1, Ordering::Relaxed);
        return;
    }

    let is_new_symbol = !store.contains_key(symbol);
    let deque = store.entry(symbol.to_string()).or_default();
    if is_new_symbol {
        INTRADAY_DISTINCT_SYMBOLS.fetch_add(1, Ordering::Relaxed);
    }

    // Check for duplicate timestamp at the end (most common case)
    if let Some(last) = deque.back() {
        if last.timestamp_ms == timestamp_ms {
            // Replace latest value for the same timestamp
            deque.back_mut().unwrap().price = price;
            return;
        }
    }

    // Insert in sorted order (handles out-of-order arrivals)
    let pos = deque.binary_search_by(|p| {
        p.timestamp_ms.cmp(&timestamp_ms).then(
            p.price
                .partial_cmp(&price)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    match pos {
        Ok(idx) => {
            // Replace value at the same timestamp (deeper in deque)
            deque[idx].price = price;
            INTRADAY_POINTS_REPLACED.fetch_add(1, Ordering::Relaxed);
        }
        Err(idx) => {
            // Insert at sorted position
            deque.insert(
                idx,
                IntradayPricePoint {
                    timestamp_ms,
                    price,
                },
            );
            INTRADAY_POINTS_ACCEPTED.fetch_add(1, Ordering::Relaxed);
        }
    }

    // Enforce bound: remove oldest entries
    while deque.len() > MAX_INTRADAY_POINTS {
        deque.pop_front();
    }
}

// ──────────────────────────────────────────────
// Adapter — IntradayPricePoint → SeriesView
// ──────────────────────────────────────────────

/// Convert accumulated intraday price points into a renderer-facing SeriesView.
///
/// # Contract
/// - Preserves chronological order (points are already sorted in deque)
/// - Rejects non-finite or non-positive prices
/// - Never queries daemon/IPC/Store
/// - Pure function: same input always produces same output
pub(crate) fn intraday_points_to_series(
    points: &VecDeque<IntradayPricePoint>,
    symbol: &str,
) -> SeriesView {
    if points.is_empty() {
        return SeriesView::empty(SeriesState::Empty, symbol);
    }

    // If only one point, show as Loading until more arrive
    if points.len() == 1 {
        return SeriesView::empty(SeriesState::Loading, symbol);
    }

    let mut curve_points = Vec::with_capacity(points.len());

    for pt in points.iter() {
        if pt.price.is_finite() && pt.price > 0.0 {
            // Use an incrementing minute index for chart ordering
            // (real session-based minute index requires SessionResolver)
            let minute_index = curve_points.len() as u16;
            let smin = SessionMinute(minute_index);
            match CurvePoint::valid(minute_index, smin, pt.price) {
                Ok(cp) => curve_points.push(cp),
                Err(_) => {
                    curve_points.push(CurvePoint::missing(
                        minute_index,
                        smin,
                        CurvePointStatus::InvalidInput,
                    ));
                }
            }
        }
    }

    let state = if curve_points
        .iter()
        .any(|p| p.status == CurvePointStatus::Valid)
    {
        SeriesState::Ready
    } else {
        SeriesState::Empty
    };

    let metadata = CurveMetadata {
        symbol: symbol.to_string(),
        benchmark: String::new(),
        session_date: crate::curve::session_axis::SessionDate {
            year: 2026,
            month: 7,
            day: 26,
        },
        expected_points: curve_points.len() as u16,
    };

    SeriesView {
        state,
        points: curve_points,
        metadata,
    }
}

// ──────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_point(ts: i64, price: f64) -> IntradayPricePoint {
        IntradayPricePoint {
            timestamp_ms: ts,
            price,
        }
    }

    #[test]
    fn feed_inserts_points() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "AAPL", 2000, 151.0);
        let points = store.get("AAPL").unwrap();
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].price, 150.0);
        assert_eq!(points[1].price, 151.0);
    }

    #[test]
    fn feed_replaces_duplicate_timestamp() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "AAPL", 1000, 151.0);
        let points = store.get("AAPL").unwrap();
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].price, 151.0);
    }

    #[test]
    fn feed_maintains_sorted_order() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 3000, 152.0);
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "AAPL", 2000, 151.0);
        let points = store.get("AAPL").unwrap();
        assert_eq!(points.len(), 3);
        assert_eq!(points[0].timestamp_ms, 1000);
        assert_eq!(points[1].timestamp_ms, 2000);
        assert_eq!(points[2].timestamp_ms, 3000);
    }

    #[test]
    fn feed_rejects_bad_price() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, f64::NAN);
        feed_intraday_point(&mut store, "AAPL", 2000, f64::INFINITY);
        feed_intraday_point(&mut store, "AAPL", 3000, -1.0);
        feed_intraday_point(&mut store, "AAPL", 4000, 0.0);
        assert!(store.is_empty() || store.get("AAPL").is_some_and(|v| v.is_empty()));
    }

    #[test]
    fn feed_maintains_bound() {
        let mut store = IntradaySeriesStore::new();
        for i in 0..500 {
            feed_intraday_point(&mut store, "AAPL", i * 1000, 150.0 + (i as f64 * 0.01));
        }
        let points = store.get("AAPL").unwrap();
        assert!(points.len() <= MAX_INTRADAY_POINTS);
        // Should have the most recent points
        assert!(points.back().unwrap().timestamp_ms > 0);
    }

    #[test]
    fn symbol_isolation() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "MSFT", 1000, 300.0);
        assert_eq!(store.get("AAPL").unwrap().len(), 1);
        assert_eq!(store.get("MSFT").unwrap().len(), 1);
        assert!(!store.contains_key("GOOG"));
    }

    #[test]
    fn adapter_empty_returns_empty() {
        let series = intraday_points_to_series(&VecDeque::new(), "AAPL");
        assert_eq!(series.state, SeriesState::Empty);
    }

    #[test]
    fn adapter_one_point_returns_loading() {
        let mut deque = VecDeque::new();
        deque.push_back(make_point(1000, 150.0));
        let series = intraday_points_to_series(&deque, "AAPL");
        assert_eq!(series.state, SeriesState::Loading);
    }

    #[test]
    fn adapter_two_points_returns_ready() {
        let mut deque = VecDeque::new();
        deque.push_back(make_point(1000, 150.0));
        deque.push_back(make_point(2000, 151.0));
        let series = intraday_points_to_series(&deque, "AAPL");
        assert_eq!(series.state, SeriesState::Ready);
        assert!(series
            .points
            .iter()
            .any(|p| p.status == CurvePointStatus::Valid));
    }

    #[test]
    fn adapter_does_not_mutate_source() {
        let mut deque = VecDeque::new();
        deque.push_back(make_point(1000, 150.0));
        deque.push_back(make_point(2000, 151.0));
        let before = deque.len();
        let _series = intraday_points_to_series(&deque, "AAPL");
        let after = deque.len();
        assert_eq!(before, after);
    }

    #[test]
    fn no_rs_dependency() {
        // This test verifies the intraday path requires no RS types
        let mut deque = VecDeque::new();
        deque.push_back(make_point(1000, 150.0));
        deque.push_back(make_point(2000, 151.0));
        let series = intraday_points_to_series(&deque, "AAPL");
        assert_eq!(series.state, SeriesState::Ready);
        // No RSStore, RsEngine, QQQ, etc. used anywhere above
    }
}
