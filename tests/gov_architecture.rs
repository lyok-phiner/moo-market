//! GOV-038 — grouped integration target: architecture contract + AOS kernel wrappers.
//!
//! Consolidation of previously standalone wrapper targets into one integration
//! binary to reduce link-unit count (GOV-038). Case files live under
//! `tests/support/gov_cases/` and are included here as modules; the shared
//! test-support surface remains `tests/support/`.

mod support;

#[path = "support/gov_cases/aos_baseline_governance.rs"]
mod aos_baseline_governance;
#[path = "support/gov_cases/aos_global_acceptance.rs"]
mod aos_global_acceptance;
#[path = "support/gov_cases/aos_kernel_schema.rs"]
mod aos_kernel_schema;
#[path = "support/gov_cases/architecture_continuous.rs"]
mod architecture_continuous;
#[path = "support/gov_cases/architecture_dashboard.rs"]
mod architecture_dashboard;
#[path = "support/gov_cases/architecture_intelligence_governance.rs"]
mod architecture_intelligence_governance;
#[path = "support/gov_cases/architecture_lifecycle.rs"]
mod architecture_lifecycle;
#[path = "support/gov_cases/architecture_metrics_framework.rs"]
mod architecture_metrics_framework;
#[path = "support/gov_cases/architecture_operating_intelligence.rs"]
mod architecture_operating_intelligence;
#[path = "support/gov_cases/architecture_operations.rs"]
mod architecture_operations;
#[path = "support/gov_cases/architecture_platform.rs"]
mod architecture_platform;
#[path = "support/gov_cases/architecture_publishing.rs"]
mod architecture_publishing;
#[path = "support/gov_cases/architecture_reporting.rs"]
mod architecture_reporting;
#[path = "support/gov_cases/architecture_trends.rs"]
mod architecture_trends;
