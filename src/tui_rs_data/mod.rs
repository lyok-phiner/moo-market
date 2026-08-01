//! RS1m Phase 6.1 — TUI RS Data Provider.
//!
//! Read-only data provider between RSStore and TUI.

pub mod intraday_series;
pub mod provider;
pub mod snapshot;
pub use intraday_series::{
    RSIntradayPoint, RSIntradaySeries, RSVerticalRange, RSZeroAxis, SeriesPointKind,
    MIN_VISIBLE_RANGE, VERTICAL_PADDING_FACTOR,
};
pub use provider::{CurveSnapshot, RSCurveDataProvider, VisibleRange};
pub use snapshot::RSIntradaySnapshot;
