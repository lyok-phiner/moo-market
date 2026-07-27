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
        "INTRADAY DIAG: events={} accepted={} replaced={} rejected={} symbols={} query_hits={} query_misses={} resets={} stale_rejected={}",
        INTRADAY_EVENTS_RECEIVED.load(Ordering::Relaxed),
        INTRADAY_POINTS_ACCEPTED.load(Ordering::Relaxed),
        INTRADAY_POINTS_REPLACED.load(Ordering::Relaxed),
        INTRADAY_POINTS_REJECTED.load(Ordering::Relaxed),
        INTRADAY_DISTINCT_SYMBOLS.load(Ordering::Relaxed),
        INTRADAY_QUERY_HITS.load(Ordering::Relaxed),
        INTRADAY_QUERY_MISSES.load(Ordering::Relaxed),
        INTRADAY_SESSION_RESETS.load(Ordering::Relaxed),
        INTRADAY_STALE_SESSION_REJECTIONS.load(Ordering::Relaxed),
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
    /// Trading-session minute index (09:30 regular US open = 0).
    pub session_index: u16,
    /// Last price at this timestamp.
    pub price: f64,
}

// ──────────────────────────────────────────────
// Intraday series store — per-symbol bounded VecDeque
// ──────────────────────────────────────────────

/// Maximum number of intraday price points to retain per symbol.
/// 390 = one full regular US trading session (6.5 hours × 60).
pub const MAX_INTRADAY_POINTS: usize = 390;

/// Per-symbol intraday series with session tracking.
#[derive(Debug, Clone)]
pub struct IntradaySeries {
    /// Session day boundary timestamp (truncated to 00:00 UTC).
    /// Used to detect session rollover.
    pub session_day_ts: i64,
    /// Ordered price points for the current session.
    pub points: VecDeque<IntradayPricePoint>,
}

impl IntradaySeries {
    fn new(timestamp_ms: i64) -> Self {
        Self {
            session_day_ts: (timestamp_ms / 86_400_000) * 86_400_000,
            points: VecDeque::with_capacity(MAX_INTRADAY_POINTS),
        }
    }

    fn is_same_session(&self, timestamp_ms: i64) -> bool {
        let day = (timestamp_ms / 86_400_000) * 86_400_000;
        day == self.session_day_ts
    }

    fn is_newer_session(&self, timestamp_ms: i64) -> bool {
        let day = (timestamp_ms / 86_400_000) * 86_400_000;
        day > self.session_day_ts
    }
}

pub(crate) static INTRADAY_SESSION_RESETS: AtomicU64 = AtomicU64::new(0);
pub(crate) static INTRADAY_STALE_SESSION_REJECTIONS: AtomicU64 = AtomicU64::new(0);

/// Bounded per-symbol store of intraday price points with session tracking.
pub type IntradaySeriesStore = std::collections::HashMap<String, IntradaySeries>;

/// Feed a new price point into the per-symbol intraday store.
///
/// # Policy
/// - **Session-aware**: Points from a different session day clear old data.
/// - **Duplicate timestamp**: Replaces the latest point at the same timestamp.
/// - **Out-of-order**: Inserted in sorted position by timestamp_ms.
/// - **Bounded**: Trims oldest entries when `MAX_INTRADAY_POINTS` is exceeded.
pub fn feed_intraday_point(
    store: &mut IntradaySeriesStore,
    symbol: &str,
    timestamp_ms: i64,
    price: f64,
) {
    let day_ts = timestamp_ms.div_euclid(86_400_000) * 86_400_000;
    let session_index = session_minute_index(timestamp_ms).unwrap_or(0);
    let _ =
        feed_intraday_point_at_session(store, symbol, timestamp_ms, day_ts, session_index, price);
}

fn session_minute_index(timestamp_ms: i64) -> Option<u16> {
    timestamp_ms
        .div_euclid(60_000)
        .rem_euclid(1_440)
        .checked_sub(570)
        .filter(|index| *index < 390)
        .map(|index| index as u16)
}

pub fn feed_intraday_point_at_session(
    store: &mut IntradaySeriesStore,
    symbol: &str,
    timestamp_ms: i64,
    session_day_ts: i64,
    session_index: u16,
    price: f64,
) -> bool {
    INTRADAY_EVENTS_RECEIVED.fetch_add(1, Ordering::Relaxed);
    if !price.is_finite() || price <= 0.0 {
        INTRADAY_POINTS_REJECTED.fetch_add(1, Ordering::Relaxed);
        return false;
    }

    let is_new_symbol = !store.contains_key(symbol);
    let series = store.entry(symbol.to_string()).or_insert_with(|| {
        INTRADAY_DISTINCT_SYMBOLS.fetch_add(1, Ordering::Relaxed);
        IntradaySeries::new(session_day_ts)
    });
    if !is_new_symbol {
        if series.is_newer_session(timestamp_ms) {
            INTRADAY_SESSION_RESETS.fetch_add(1, Ordering::Relaxed);
            *series = IntradaySeries::new(session_day_ts);
        } else if !series.is_same_session(timestamp_ms) {
            INTRADAY_STALE_SESSION_REJECTIONS.fetch_add(1, Ordering::Relaxed);
            return false;
        }
    }

    let points = &mut series.points;
    if let Some(index) = points
        .iter()
        .position(|point| point.timestamp_ms == timestamp_ms)
    {
        if points[index].price == price && points[index].session_index == session_index {
            return false;
        }
        points[index].price = price;
        points[index].session_index = session_index;
        INTRADAY_POINTS_REPLACED.fetch_add(1, Ordering::Relaxed);
        crate::tui::chart_graphics::state::bump_series_revision();
        return true;
    }

    let index = points.partition_point(|point| point.timestamp_ms < timestamp_ms);
    points.insert(
        index,
        IntradayPricePoint {
            timestamp_ms,
            session_index,
            price,
        },
    );
    INTRADAY_POINTS_ACCEPTED.fetch_add(1, Ordering::Relaxed);
    crate::tui::chart_graphics::state::bump_series_revision();
    while points.len() > MAX_INTRADAY_POINTS {
        points.pop_front();
    }
    true
}

/// Log intraday store state for a given symbol.
/// Used for trace diagnostics.
pub fn log_intraday_store_state(store: &IntradaySeriesStore, symbol: &str) {
    if let Some(series) = store.get(symbol) {
        let count = series.points.len();
        let first_ts = series.points.front().map(|p| p.timestamp_ms).unwrap_or(0);
        let last_ts = series.points.back().map(|p| p.timestamp_ms).unwrap_or(0);
        tracing::info!(
            ?symbol,
            stage = "tui_store",
            points = count,
            first_ts = first_ts,
            last_ts = last_ts,
            "INTRADAY_TRACE"
        );
    }
}

// ──────────────────────────────────────────────
// Adapter — IntradayPricePoint → SeriesView
// ──────────────────────────────────────────────

/// Create a deterministic development fixture using the production SeriesView adapter.
/// Enabled only by `MOO_INTRADAY_FIXTURE=1`; it does not bypass the graphics runtime.
pub(crate) fn fixture_intraday_series(symbol: &str) -> SeriesView {
    let base = 100.0;
    let points: Vec<IntradayPricePoint> = (0..60)
        .map(|index| {
            let wave = ((index as f64) * 0.35).sin() * 2.0;
            let slope = index as f64 * 0.08;
            IntradayPricePoint {
                timestamp_ms: 1_750_000_000_000 + index * 60_000,
                session_index: index as u16,
                price: base + slope + wave,
            }
        })
        .collect();
    intraday_points_to_series(&points.into_iter().collect(), symbol)
}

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
    let session_minutes = 390u16;

    for pt in points.iter() {
        if pt.price.is_finite() && pt.price > 0.0 {
            // Derive the session position from market timestamp, not arrival
            // order. OpenD timeline strings are market-local timestamps.
            let minute_index = pt.session_index;
            if minute_index >= session_minutes {
                continue;
            }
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
            timestamp_ms: 34_200_000 + ts,
            session_index: (ts / 60_000).clamp(0, 389) as u16,
            price,
        }
    }

    fn points<'a>(
        store: &'a IntradaySeriesStore,
        symbol: &str,
    ) -> &'a VecDeque<IntradayPricePoint> {
        &store.get(symbol).unwrap().points
    }

    #[test]
    fn feed_inserts_points() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "AAPL", 2000, 151.0);
        let pts = points(&store, "AAPL");
        assert_eq!(pts.len(), 2);
        assert_eq!(pts[0].price, 150.0);
        assert_eq!(pts[1].price, 151.0);
    }

    #[test]
    fn feed_replaces_duplicate_timestamp() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "AAPL", 1000, 151.0);
        let pts = points(&store, "AAPL");
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].price, 151.0);
    }

    #[test]
    fn feed_maintains_sorted_order() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 3000, 152.0);
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "AAPL", 2000, 151.0);
        let pts = points(&store, "AAPL");
        assert_eq!(pts.len(), 3);
        assert_eq!(pts[0].timestamp_ms, 1000);
        assert_eq!(pts[1].timestamp_ms, 2000);
        assert_eq!(pts[2].timestamp_ms, 3000);
    }

    #[test]
    fn feed_rejects_bad_price() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, f64::NAN);
        feed_intraday_point(&mut store, "AAPL", 2000, f64::INFINITY);
        feed_intraday_point(&mut store, "AAPL", 3000, -1.0);
        feed_intraday_point(&mut store, "AAPL", 4000, 0.0);
        assert!(store.is_empty() || store.get("AAPL").is_some_and(|s| s.points.is_empty()));
    }

    #[test]
    fn feed_maintains_bound() {
        let mut store = IntradaySeriesStore::new();
        for i in 0..500 {
            feed_intraday_point(&mut store, "AAPL", i * 1000, 150.0 + (i as f64 * 0.01));
        }
        let pts = points(&store, "AAPL");
        assert!(pts.len() <= MAX_INTRADAY_POINTS);
        assert!(pts.back().unwrap().timestamp_ms > 0);
    }

    #[test]
    fn symbol_isolation() {
        let mut store = IntradaySeriesStore::new();
        feed_intraday_point(&mut store, "AAPL", 1000, 150.0);
        feed_intraday_point(&mut store, "MSFT", 1000, 300.0);
        assert_eq!(points(&store, "AAPL").len(), 1);
        assert_eq!(points(&store, "MSFT").len(), 1);
        assert!(!store.contains_key("GOOG"));
    }

    #[test]
    fn new_session_clears_old_points() {
        let mut store = IntradaySeriesStore::new();
        // Session day 1: timestamp in day 1
        let day1 = 100_000_000i64; // some day
        let day2 = day1 + 86_400_000; // next day
        feed_intraday_point(&mut store, "AAPL", day1, 150.0);
        assert_eq!(points(&store, "AAPL").len(), 1);
        // Session day 2: should clear day 1
        feed_intraday_point(&mut store, "AAPL", day2, 151.0);
        let pts = points(&store, "AAPL");
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].price, 151.0);
    }

    #[test]
    fn stale_session_rejected() {
        let mut store = IntradaySeriesStore::new();
        let day1 = 200_000_000i64;
        let day2 = day1 + 86_400_000;
        // Feed day 2 first
        feed_intraday_point(&mut store, "AAPL", day2, 151.0);
        assert_eq!(points(&store, "AAPL").len(), 1);
        // Stale day 1: should be rejected
        feed_intraday_point(&mut store, "AAPL", day1, 150.0);
        let pts = points(&store, "AAPL");
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].price, 151.0);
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
