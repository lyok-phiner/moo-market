use std::collections::BTreeSet;

use super::akg_platform_integration::{PlatformDomain, PlatformIntegrationReport};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct IntegrationServiceResult {
    pub service_id: String,
    pub domain: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformIntegrationServicesReport {
    pub services: BTreeSet<IntegrationServiceResult>,
    pub coordinated: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct PlatformIntegrationServices;

impl PlatformIntegrationServices {
    pub fn coordinate(
        integration: &PlatformIntegrationReport,
    ) -> PlatformIntegrationServicesReport {
        let services = integration
            .domains
            .iter()
            .map(service_result)
            .collect::<BTreeSet<_>>();
        let evidence_continuous = integration.evidence_continuous
            && services.iter().all(|service| !service.evidence.is_empty());
        let coordinated = integration.integrated
            && integration.deterministic
            && integration.read_only
            && evidence_continuous
            && services
                .iter()
                .all(|service| service.passed && service.read_only);
        PlatformIntegrationServicesReport {
            services,
            coordinated,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if coordinated {
                "Platform integration services are coordinated with continuous evidence.".into()
            } else {
                "Platform integration services require governance review.".into()
            },
        }
    }
}

fn service_result(domain: &PlatformDomain) -> IntegrationServiceResult {
    IntegrationServiceResult {
        service_id: format!("platform.integration.{}", domain.id),
        domain: domain.id.clone(),
        passed: domain.passed,
        evidence: domain.evidence.clone(),
        authority: "AOS Kernel".into(),
        read_only: true,
    }
}
