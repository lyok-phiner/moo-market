//! RS1m Phase 4.3.3 — One-Minute Bar Aggregator.
//!
//! Aggregates `NormalizedMarketEvent` values into `OneMinuteBar` instances.
//! No SessionCache, Calculator, or TUI dependency.

pub mod core;
pub use core::{BarAggregator, MinuteBucket, RolloverOutcome};
