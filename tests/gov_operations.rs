//! GOV-038 — grouped integration target: operations + governance contract wrappers.
//!
//! Consolidation of previously standalone wrapper targets into one integration
//! binary to reduce link-unit count (GOV-038). Case files live under
//! `tests/support/gov_cases/` and are included here as modules; the shared
//! test-support surface remains `tests/support/`.

mod support;

#[path = "support/gov_cases/governance_compliance.rs"]
mod governance_compliance;
#[path = "support/gov_cases/governance_excellence.rs"]
mod governance_excellence;
#[path = "support/gov_cases/governance_lifecycle.rs"]
mod governance_lifecycle;
#[path = "support/gov_cases/governance_observability.rs"]
mod governance_observability;
#[path = "support/gov_cases/governance_optimization.rs"]
mod governance_optimization;
#[path = "support/gov_cases/governance_policy.rs"]
mod governance_policy;
#[path = "support/gov_cases/operations_coordination.rs"]
mod operations_coordination;
#[path = "support/gov_cases/operations_excellence.rs"]
mod operations_excellence;
#[path = "support/gov_cases/operations_execution.rs"]
mod operations_execution;
#[path = "support/gov_cases/operations_observability.rs"]
mod operations_observability;
#[path = "support/gov_cases/operations_optimization.rs"]
mod operations_optimization;
#[path = "support/gov_cases/operations_scheduling.rs"]
mod operations_scheduling;
