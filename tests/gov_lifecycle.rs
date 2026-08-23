//! GOV-038 — grouped integration target: lifecycle + knowledge contract wrappers.
//!
//! Consolidation of previously standalone wrapper targets into one integration
//! binary to reduce link-unit count (GOV-038). Case files live under
//! `tests/support/gov_cases/` and are included here as modules; the shared
//! test-support surface remains `tests/support/`.

mod support;

#[path = "support/gov_cases/knowledge_services.rs"]
mod knowledge_services;
#[path = "support/gov_cases/lifecycle_assurance.rs"]
mod lifecycle_assurance;
#[path = "support/gov_cases/lifecycle_coordination.rs"]
mod lifecycle_coordination;
#[path = "support/gov_cases/lifecycle_observability.rs"]
mod lifecycle_observability;
#[path = "support/gov_cases/lifecycle_optimization.rs"]
mod lifecycle_optimization;
#[path = "support/gov_cases/lifecycle_planning.rs"]
mod lifecycle_planning;
#[path = "support/gov_cases/lifecycle_scheduling.rs"]
mod lifecycle_scheduling;
