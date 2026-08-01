//! RS1m Phase 6.1 — TUI RS Data Provider.
//!
//! Read-only data provider between RSStore and TUI.

pub mod provider;
pub mod snapshot;
pub use provider::{CurveSnapshot, RSCurveDataProvider, VisibleRange};
pub use snapshot::RSIntradaySnapshot;
