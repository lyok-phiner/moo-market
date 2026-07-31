use std::collections::BTreeSet;

use super::akg_platform_lifecycle::PlatformLifecycleIntegrationReport;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnifiedService {
    pub id: String,
    pub domain: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedServicesReport {
    pub services: Vec<UnifiedService>,
    pub unified: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct ArchitectureIntelligenceUnifiedServices;

impl ArchitectureIntelligenceUnifiedServices {
    pub fn unify(platform_lifecycle: &PlatformLifecycleIntegrationReport) -> UnifiedServicesReport {
        let services = platform_lifecycle
            .stages
            .iter()
            .map(|stage| UnifiedService {
                id: format!("unified.{}", stage.id),
                domain: stage.id.clone(),
                passed: stage.passed,
                evidence: stage.evidence.clone(),
                authority: "AOS Kernel".into(),
                read_only: true,
            })
            .collect::<Vec<_>>();
        let evidence_continuous = platform_lifecycle.evidence_continuous
            && services.iter().all(|service| !service.evidence.is_empty());
        let unified = platform_lifecycle.integrated
            && platform_lifecycle.deterministic
            && platform_lifecycle.read_only
            && evidence_continuous
            && services
                .iter()
                .all(|service| service.passed && service.read_only);
        UnifiedServicesReport {
            services,
            unified,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if unified {
                "Architecture Intelligence services are unified with continuous evidence.".into()
            } else {
                "Unified services require governance review.".into()
            },
        }
    }
}
