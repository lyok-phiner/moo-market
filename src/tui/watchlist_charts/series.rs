//! RS-TUI Phase 004 — SeriesView + RS Adapter
//!
//! Renderer-facing series model and stateless RS adapter.
//! No store, IPC, or daemon access. Reuses existing CurveSeries infrastructure.
//!
//! # Data flow
//! ```text
//! RSStore → DaySeries<RS1mSample>
//!     ↓ (rs_series_from adapter — pure function)
//! SeriesView
//!     ↓ (series_view_to_curve)
//! CurveSeries
//!     ↓ (Viewport::auto().map())
//! ViewportResult
//!     ↓ (Sampler::sample())
//! ScreenSeries
//!     ↓ (UnicodeRenderer::render())
//! UnicodeBuffer → displayed in RsRect
//! ```

use crate::curve::model::{CurveMetadata, CurvePoint, CurvePointStatus, CurveSeries};
use crate::curve::session_axis::{SessionDate, SessionMinute};
use crate::tui::watchlist_charts::model::SeriesState;
use moo_domain::{DaySeries, MinuteIndex, RS1mSample, Symbol};

// ──────────────────────────────────────────────
// SeriesView — renderer-facing series model
// ──────────────────────────────────────────────

/// Renderer-facing series model.
///
/// Independent of all domain types (RS, intraday, volume).
/// Preserves chronological order. Finite numeric values only.
/// Reusable by future intraday and volume adapters.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SeriesView {
    /// The current state of the series (Loading/Ready/Empty/Stale/Error).
    pub state: SeriesState,
    /// Data points in chronological order.
    pub points: Vec<CurvePoint>,
    /// Metadata describing the series (label, session, etc.).
    pub metadata: CurveMetadata,
}

impl SeriesView {
    /// Create an empty series view with a given state.
    pub fn empty(state: SeriesState, symbol: &str) -> Self {
        Self {
            state,
            points: Vec::new(),
            metadata: CurveMetadata {
                symbol: symbol.to_string(),
                benchmark: String::new(),
                session_date: SessionDate {
                    year: 2026,
                    month: 7,
                    day: 26,
                },
                expected_points: 0,
            },
        }
    }
}

// ──────────────────────────────────────────────
// RS Adapter — stateless, pure function
// ──────────────────────────────────────────────

/// Translate a `DaySeries<RS1mSample>` for one symbol into a `SeriesView`.
///
/// # Contract
/// - Preserves chronological order
/// - Rejects non-finite values (maps to `CurvePointStatus::InvalidInput`)
/// - Never recomputes RS
/// - Never sorts the complete watchlist
/// - Never mutates the source series
/// - Pure function, no side effects
pub(crate) fn rs_series_from(series: &DaySeries<RS1mSample>, symbol: &Symbol) -> SeriesView {
    build_series_view(series.capacity_minutes(), series.iter_slots(), symbol)
}

/// Adapter from the immutable `RSIntradaySnapshot` to the renderer series.
/// The chart panel consumes snapshots only (audit-enforced).
pub(crate) fn rs_series_from_snapshot(
    snapshot: &crate::tui_rs_data::RSIntradaySnapshot,
    symbol: &Symbol,
) -> SeriesView {
    build_series_view(snapshot.samples().len(), snapshot.slots(), symbol)
}

/// Shared pure adapter: maps samples (in minute order) to curve points.
/// Only `Valid` samples become curve points.
fn build_series_view<'a>(
    total_slots: usize,
    slots: impl Iterator<Item = (MinuteIndex, Option<&'a RS1mSample>)> + 'a,
    symbol: &Symbol,
) -> SeriesView {
    let mut points = Vec::with_capacity(total_slots);

    for (minute_idx, slot) in slots {
        let idx = minute_idx.as_usize() as u16;
        let smin = SessionMinute(idx);

        match slot {
            Some(sample) => {
                let status = match sample.status {
                    moo_domain::RS1mSampleStatus::Valid => match sample.value {
                        Some(ref val) if val.as_decimal().is_finite() => {
                            match CurvePoint::valid(idx, smin, val.as_decimal()) {
                                Ok(pt) => {
                                    points.push(pt);
                                    continue;
                                }
                                Err(_) => CurvePointStatus::InvalidInput,
                            }
                        }
                        _ => CurvePointStatus::InvalidInput,
                    },
                    // Only Valid samples become curve points. Pending minutes
                    // (may still be completed) and Missing minutes (finally
                    // absent) render as gaps; Invalid samples break the line.
                    moo_domain::RS1mSampleStatus::PendingTrackedBar
                    | moo_domain::RS1mSampleStatus::PendingBenchmarkBar => {
                        CurvePointStatus::NotAvailableYet
                    }
                    moo_domain::RS1mSampleStatus::MissingTrackedBar
                    | moo_domain::RS1mSampleStatus::MissingBenchmarkBar
                    | moo_domain::RS1mSampleStatus::MissingBothBars
                    | moo_domain::RS1mSampleStatus::OutsideSession => {
                        CurvePointStatus::MissingTrackedBar
                    }
                    moo_domain::RS1mSampleStatus::MismatchedMinute
                    | moo_domain::RS1mSampleStatus::InvalidTrackedBar
                    | moo_domain::RS1mSampleStatus::InvalidBenchmarkBar
                    | moo_domain::RS1mSampleStatus::InvalidPriorClose
                    | moo_domain::RS1mSampleStatus::SessionBoundaryReset => {
                        CurvePointStatus::InvalidInput
                    }
                };
                points.push(CurvePoint::missing(idx, smin, status));
            }
            None => {
                points.push(CurvePoint::missing(
                    idx,
                    smin,
                    CurvePointStatus::NotAvailableYet,
                ));
            }
        }
    }

    let state = if points.iter().any(|pt| pt.status == CurvePointStatus::Valid) {
        SeriesState::Ready
    } else {
        SeriesState::Empty
    };

    let metadata = CurveMetadata {
        symbol: symbol.as_str().to_string(),
        benchmark: String::new(),
        session_date: SessionDate {
            year: 2026,
            month: 7,
            day: 26,
        },
        expected_points: total_slots as u16,
    };

    SeriesView {
        state,
        points,
        metadata,
    }
}

// ──────────────────────────────────────────────
// Build CurveSeries from SeriesView
// ──────────────────────────────────────────────

/// Convert a `SeriesView` into a `CurveSeries` for the Viewport/Sampler pipeline.
/// Returns `None` if the series has no points.
pub(crate) fn series_view_to_curve(series: &SeriesView) -> Option<CurveSeries> {
    if series.points.is_empty() {
        return None;
    }
    CurveSeries::new(series.metadata.clone(), series.points.clone()).ok()
}

// ──────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{MinuteIndex, RS1mSampleStatus, Rs1mValue};

    fn sample(value: Option<f64>, status: RS1mSampleStatus) -> RS1mSample {
        RS1mSample {
            symbol: Symbol::parse("AAPL.US").unwrap(),
            benchmark: Symbol::parse("QQQ.US").unwrap(),
            minute_ts: moo_domain::UtcMillis::from_unix_millis(0),
            value: value.map(|v| Rs1mValue::try_new(v).unwrap()),
            symbol_return: None,
            benchmark_return: None,
            status,
            quality: Default::default(),
        }
    }

    fn make_symbol(name: &str) -> Symbol {
        Symbol::parse(name).unwrap()
    }

    #[test]
    fn empty_day_series_returns_empty_view() {
        let series = DaySeries::default();
        let view = rs_series_from(&series, &make_symbol("AAPL.US"));
        assert_eq!(view.state, SeriesState::Empty);
    }

    #[test]
    fn valid_samples_become_ready_view() {
        let mut ds = DaySeries::default();
        ds.insert(
            MinuteIndex::try_new(0).unwrap(),
            sample(Some(1.0), RS1mSampleStatus::Valid),
        );
        ds.insert(
            MinuteIndex::try_new(1).unwrap(),
            sample(Some(2.0), RS1mSampleStatus::Valid),
        );
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        assert_eq!(view.state, SeriesState::Ready);
        assert!(view
            .points
            .iter()
            .any(|pt| pt.status == CurvePointStatus::Valid));
    }

    #[test]
    fn missing_value_is_rejected() {
        let mut ds = DaySeries::default();
        // Insert a sample with None value (possible in RS1mSample)
        ds.insert(
            MinuteIndex::try_new(0).unwrap(),
            RS1mSample {
                symbol: Symbol::parse("AAPL.US").unwrap(),
                benchmark: Symbol::parse("QQQ.US").unwrap(),
                minute_ts: moo_domain::UtcMillis::from_unix_millis(0),
                value: None,
                symbol_return: None,
                benchmark_return: None,
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
        );
        ds.insert(
            MinuteIndex::try_new(1).unwrap(),
            sample(Some(1.0), RS1mSampleStatus::Valid),
        );
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        // First point should be InvalidInput (None value), second should be Valid
        let pts: Vec<_> = view
            .points
            .iter()
            .filter(|pt| pt.status == CurvePointStatus::Valid)
            .collect();
        assert_eq!(pts.len(), 1, "only one valid point expected");
    }

    #[test]
    fn pending_status_renders_as_not_available() {
        let mut ds = DaySeries::default();
        ds.insert(
            MinuteIndex::try_new(0).unwrap(),
            sample(Some(1.0), RS1mSampleStatus::PendingTrackedBar),
        );
        ds.insert(
            MinuteIndex::try_new(1).unwrap(),
            sample(Some(2.0), RS1mSampleStatus::PendingBenchmarkBar),
        );
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        assert_eq!(view.state, SeriesState::Empty);
        assert!(view
            .points
            .iter()
            .all(|pt| pt.status == CurvePointStatus::NotAvailableYet));
        assert!(!view
            .points
            .iter()
            .any(|pt| pt.status == CurvePointStatus::Valid));
    }

    #[test]
    fn missing_status_renders_as_missing_gap() {
        let mut ds = DaySeries::default();
        for (m, status) in [
            (0, RS1mSampleStatus::MissingTrackedBar),
            (1, RS1mSampleStatus::MissingBenchmarkBar),
            (2, RS1mSampleStatus::MissingBothBars),
            (3, RS1mSampleStatus::OutsideSession),
        ] {
            ds.insert(MinuteIndex::try_new(m).unwrap(), sample(None, status));
        }
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        assert_eq!(view.state, SeriesState::Empty);
        for m in 0..4usize {
            assert_eq!(view.points[m].status, CurvePointStatus::MissingTrackedBar);
        }
        assert!(!view
            .points
            .iter()
            .any(|pt| pt.status == CurvePointStatus::Valid));
    }

    #[test]
    fn invalid_status_renders_as_invalid_gap_not_point() {
        let mut ds = DaySeries::default();
        for (m, status) in [
            (0, RS1mSampleStatus::MismatchedMinute),
            (1, RS1mSampleStatus::InvalidTrackedBar),
            (2, RS1mSampleStatus::InvalidBenchmarkBar),
            (3, RS1mSampleStatus::InvalidPriorClose),
            (4, RS1mSampleStatus::SessionBoundaryReset),
        ] {
            ds.insert(MinuteIndex::try_new(m).unwrap(), sample(None, status));
        }
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        for m in 0..5usize {
            assert_eq!(view.points[m].status, CurvePointStatus::InvalidInput);
        }
        assert!(!view
            .points
            .iter()
            .any(|pt| pt.status == CurvePointStatus::Valid));
    }

    #[test]
    fn adapter_does_not_mutate_source() {
        let mut ds = DaySeries::default();
        ds.insert(
            MinuteIndex::try_new(0).unwrap(),
            sample(Some(42.0), RS1mSampleStatus::Valid),
        );
        let before = ds.get(MinuteIndex::try_new(0).unwrap()).cloned();
        let _view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        let after = ds.get(MinuteIndex::try_new(0).unwrap()).cloned();
        assert_eq!(before, after, "adapter must not mutate source");
    }

    #[test]
    fn series_view_to_curve_conversion() {
        let mut ds = DaySeries::default();
        ds.insert(
            MinuteIndex::try_new(0).unwrap(),
            sample(Some(1.0), RS1mSampleStatus::Valid),
        );
        ds.insert(
            MinuteIndex::try_new(1).unwrap(),
            sample(Some(2.0), RS1mSampleStatus::Valid),
        );
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        let curve = series_view_to_curve(&view);
        assert!(curve.is_some());
        assert!(curve.unwrap().points.len() >= 2);
    }

    #[test]
    fn empty_series_returns_none_curve() {
        let view = SeriesView::empty(SeriesState::Empty, "TEST");
        assert!(series_view_to_curve(&view).is_none());
    }

    #[test]
    fn state_is_empty_when_no_valid_points() {
        let ds = DaySeries::default();
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        // DaySeries::default() has no samples → all slots are NotAvailableYet
        assert_eq!(view.state, SeriesState::Empty);
    }

    #[test]
    fn chronological_order_is_preserved() {
        let mut ds = DaySeries::default();
        // Insert out of order
        ds.insert(
            MinuteIndex::try_new(5).unwrap(),
            sample(Some(5.0), RS1mSampleStatus::Valid),
        );
        ds.insert(
            MinuteIndex::try_new(0).unwrap(),
            sample(Some(0.0), RS1mSampleStatus::Valid),
        );
        let view = rs_series_from(&ds, &make_symbol("AAPL.US"));
        // iter_slots() returns in Slot order (0..390), so points should be sorted
        let mut last_idx = 0u16;
        let mut found = 0;
        for pt in &view.points {
            if pt.status == CurvePointStatus::Valid {
                assert!(
                    pt.session_index >= last_idx,
                    "points must be in chronological order"
                );
                last_idx = pt.session_index;
                found += 1;
            }
        }
        assert_eq!(found, 2, "both valid points should be present");
    }
}
