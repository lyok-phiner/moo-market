//! RS1m Phase 7.1 — End-to-End Runtime Integration.
//!
//! Connects the complete runtime pipeline from market data ingestion
//! through RS rendering. Single application runtime drives the full pipeline.

pub mod engine;
pub mod hydration;
mod minutebar_product;
pub mod pipeline;
mod rs1m_product_shadow;
pub mod rs_health;
pub mod rs_hydration_batch;
pub(super) mod rs_rebind_preparation;
pub mod rs_trace;
pub mod session;
pub use pipeline::RSPipelineRuntime;
