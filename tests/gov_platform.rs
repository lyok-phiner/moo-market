//! GOV-038 — grouped integration target: platform + unified contract wrappers.
//!
//! Consolidation of previously standalone wrapper targets into one integration
//! binary to reduce link-unit count (GOV-038). Case files live under
//! `tests/support/gov_cases/` and are included here as modules; the shared
//! test-support surface remains `tests/support/`.

mod support;

#[path = "support/gov_cases/platform_assurance.rs"]
mod platform_assurance;
#[path = "support/gov_cases/platform_coordination.rs"]
mod platform_coordination;
#[path = "support/gov_cases/platform_distribution.rs"]
mod platform_distribution;
#[path = "support/gov_cases/platform_ecosystem.rs"]
mod platform_ecosystem;
#[path = "support/gov_cases/platform_excellence.rs"]
mod platform_excellence;
#[path = "support/gov_cases/platform_extensions.rs"]
mod platform_extensions;
#[path = "support/gov_cases/platform_gateway.rs"]
mod platform_gateway;
#[path = "support/gov_cases/platform_integration.rs"]
mod platform_integration;
#[path = "support/gov_cases/platform_lifecycle.rs"]
mod platform_lifecycle;
#[path = "support/gov_cases/platform_orchestration.rs"]
mod platform_orchestration;
#[path = "support/gov_cases/platform_sdk.rs"]
mod platform_sdk;
#[path = "support/gov_cases/platform_services.rs"]
mod platform_services;
#[path = "support/gov_cases/platform_services_integration.rs"]
mod platform_services_integration;
#[path = "support/gov_cases/unified_assurance.rs"]
mod unified_assurance;
#[path = "support/gov_cases/unified_catalog.rs"]
mod unified_catalog;
#[path = "support/gov_cases/unified_discovery.rs"]
mod unified_discovery;
#[path = "support/gov_cases/unified_excellence.rs"]
mod unified_excellence;
#[path = "support/gov_cases/unified_orchestration.rs"]
mod unified_orchestration;
#[path = "support/gov_cases/unified_registry.rs"]
mod unified_registry;
#[path = "support/gov_cases/unified_services.rs"]
mod unified_services;
