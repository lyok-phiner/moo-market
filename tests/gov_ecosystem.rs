//! GOV-038 — grouped integration target: ecosystem contract wrappers.
//!
//! Consolidation of previously standalone wrapper targets into one integration
//! binary to reduce link-unit count (GOV-038). Case files live under
//! `tests/support/gov_cases/` and are included here as modules; the shared
//! test-support surface remains `tests/support/`.

mod support;

#[path = "support/gov_cases/ecosystem_architecture.rs"]
mod ecosystem_architecture;
#[path = "support/gov_cases/ecosystem_assurance.rs"]
mod ecosystem_assurance;
#[path = "support/gov_cases/ecosystem_collaboration.rs"]
mod ecosystem_collaboration;
#[path = "support/gov_cases/ecosystem_compliance.rs"]
mod ecosystem_compliance;
#[path = "support/gov_cases/ecosystem_federation.rs"]
mod ecosystem_federation;
#[path = "support/gov_cases/ecosystem_governance.rs"]
mod ecosystem_governance;
#[path = "support/gov_cases/ecosystem_trust.rs"]
mod ecosystem_trust;
