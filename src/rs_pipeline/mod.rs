//! RS1m Phase 5.1 — RS1m Calculation Pipeline.
//!
//! Computes RS1m from SessionCache using the existing stateless calculator.
//! Read-only access to SessionCache; calculator remains stateless.

pub mod incremental;
pub mod pipeline;
pub use incremental::IncrementalRSUpdatePipeline;
pub use pipeline::RSCalculationPipeline;
