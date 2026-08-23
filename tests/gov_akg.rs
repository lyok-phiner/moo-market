//! GOV-038 — grouped integration target: architecture knowledge graph (akg) contracts.
//!
//! Consolidation of previously standalone `tests/akg_*.rs` wrapper targets into
//! one integration binary to reduce link-unit count (GOV-038). Case files live
//! under `tests/support/gov_cases/` and are included here as modules; the shared
//! test-support surface remains `tests/support/`.

mod support;

#[path = "support/gov_cases/akg_autonomous.rs"]
mod akg_autonomous;
#[path = "support/gov_cases/akg_governance.rs"]
mod akg_governance;
#[path = "support/gov_cases/akg_insights.rs"]
mod akg_insights;
#[path = "support/gov_cases/akg_planning.rs"]
mod akg_planning;
#[path = "support/gov_cases/akg_projection_engine.rs"]
mod akg_projection_engine;
#[path = "support/gov_cases/akg_query_analysis.rs"]
mod akg_query_analysis;
#[path = "support/gov_cases/akg_schema.rs"]
mod akg_schema;
