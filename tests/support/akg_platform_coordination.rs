use std::collections::BTreeSet;

use super::akg_platform_services_integration::{
    IntegrationServiceResult, PlatformIntegrationServicesReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlatformCoordinationStep {
    pub sequence: u64,
    pub service_id: String,
    pub domain: String,
    pub synchronized: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformCoordinationReport {
    pub steps: Vec<PlatformCoordinationStep>,
    pub synchronized: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct PlatformCoordination;

impl PlatformCoordination {
    pub fn coordinate(services: &PlatformIntegrationServicesReport) -> PlatformCoordinationReport {
        let steps = services
            .services
            .iter()
            .enumerate()
            .map(|(index, service)| coordination_step(index as u64 + 1, service))
            .collect::<Vec<_>>();
        let ordered = steps
            .windows(2)
            .all(|window| window[0].sequence < window[1].sequence);
        let evidence_continuous =
            services.evidence_continuous && steps.iter().all(|step| !step.evidence.is_empty());
        let synchronized = services.coordinated
            && ordered
            && evidence_continuous
            && steps.iter().all(|step| step.synchronized && step.read_only);
        PlatformCoordinationReport {
            steps,
            synchronized,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if synchronized {
                "Platform domains are synchronized with continuous evidence.".into()
            } else {
                "Platform coordination requires governance review.".into()
            },
        }
    }
}

fn coordination_step(
    sequence: u64,
    service: &IntegrationServiceResult,
) -> PlatformCoordinationStep {
    PlatformCoordinationStep {
        sequence,
        service_id: service.service_id.clone(),
        domain: service.domain.clone(),
        synchronized: service.passed,
        evidence: service.evidence.clone(),
        authority: "AOS Kernel".into(),
        read_only: service.read_only,
    }
}
