//! RS1m Phase 4.4.1 — SessionCache Event Ingestion.
//!
//! Integrates completed `OneMinuteBar` objects (from `BarAggregator`) into
//! the domain `SessionCache`. `SessionCache` becomes the sole owner of
//! intraday minute history.

pub mod session_ingestion;
pub use session_ingestion::{ingest_completed_bar, IngestionOutcome};
