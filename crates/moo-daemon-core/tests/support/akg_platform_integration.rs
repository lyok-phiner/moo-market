use std::collections::BTreeSet;

use super::{
    akg_governance_lifecycle::GovernanceLifecycleIntegrationReport,
    akg_operations::OperationsReport, akg_platform::PlatformSnapshot,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlatformDomain {
    pub id: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformIntegrationReport {
    pub domains: Vec<PlatformDomain>,
    pub integrated: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct ArchitectureIntelligencePlatformIntegration;

impl ArchitectureIntelligencePlatformIntegration {
    pub fn integrate(
        platform: &PlatformSnapshot,
        operations: &OperationsReport,
        governance: &GovernanceLifecycleIntegrationReport,
    ) -> PlatformIntegrationReport {
        let domains = vec![
            domain(
                "architecture",
                platform.metrics.health_score == 100,
                platform
                    .metrics
                    .metrics
                    .iter()
                    .flat_map(|metric| metric.evidence.iter().cloned())
                    .collect(),
            ),
            domain(
                "lifecycle",
                governance.integrated,
                governance
                    .stages
                    .iter()
                    .flat_map(|stage| stage.evidence.iter().cloned())
                    .collect(),
            ),
            domain(
                "operations",
                operations.deterministic && operations.assurance.ready,
                operations
                    .workflows
                    .iter()
                    .flat_map(|workflow| workflow.evidence.iter().cloned())
                    .collect(),
            ),
            domain(
                "governance",
                governance.integrated,
                governance
                    .stages
                    .iter()
                    .flat_map(|stage| stage.evidence.iter().cloned())
                    .collect(),
            ),
        ];
        let evidence_continuous = domains.iter().all(|domain| !domain.evidence.is_empty());
        let integrated = platform.metrics.health_score == 100
            && !platform.continuous.refreshes.is_empty()
            && operations.deterministic
            && operations.assurance.ready
            && governance.integrated
            && evidence_continuous;
        PlatformIntegrationReport {
            domains,
            integrated,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if integrated {
                "Architecture Intelligence platform domains are integrated with continuous evidence."
                    .into()
            } else {
                "Architecture Intelligence platform integration requires review.".into()
            },
        }
    }
}

fn domain(id: &str, passed: bool, evidence: BTreeSet<String>) -> PlatformDomain {
    PlatformDomain {
        id: id.into(),
        passed,
        evidence,
        authority: "AOS Kernel".into(),
    }
}
