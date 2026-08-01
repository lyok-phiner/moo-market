//! RS1m Phase 5.2 — Incremental RS1m Update Pipeline.
//!
//! Computes RS1m from SessionCache using the existing stateless calculator.
//! Read-only access to SessionCache; calculator remains stateless.
//!
//! The legacy batch `RSCalculationPipeline` was removed in Phase 000O.5:
//! production RS1m is incremental only (see `RsEngine::reconcile_pair`).

pub mod incremental;
pub use incremental::IncrementalRSUpdatePipeline;
