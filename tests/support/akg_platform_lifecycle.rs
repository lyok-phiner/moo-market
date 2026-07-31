use std::collections::BTreeSet;

use super::{
    akg_lifecycle::LifecycleReport, akg_platform_assurance::PlatformAssuranceReport,
    akg_platform_coordination::PlatformCoordinationReport,
    akg_platform_excellence::PlatformExcellenceReport,
    akg_platform_integration::PlatformIntegrationReport,
    akg_platform_orchestration::PlatformOrchestrationReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlatformLifecycleStage {
    pub id: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformLifecycleIntegrationReport {
    pub stages: Vec<PlatformLifecycleStage>,
    pub integrated: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct PlatformLifecycleIntegration;

impl PlatformLifecycleIntegration {
    pub fn integrate(
        lifecycle: &LifecycleReport,
        integration: &PlatformIntegrationReport,
        coordination: &PlatformCoordinationReport,
        orchestration: &PlatformOrchestrationReport,
        assurance: &PlatformAssuranceReport,
        excellence: &PlatformExcellenceReport,
    ) -> PlatformLifecycleIntegrationReport {
        let stages = vec![
            stage(
                "lifecycle",
                lifecycle.complete,
                lifecycle
                    .checkpoints
                    .iter()
                    .flat_map(|checkpoint| checkpoint.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "integration",
                integration.integrated,
                integration
                    .domains
                    .iter()
                    .flat_map(|domain| domain.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "coordination",
                coordination.synchronized,
                coordination
                    .steps
                    .iter()
                    .flat_map(|step| step.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "orchestration",
                orchestration.orchestrated,
                orchestration
                    .workflows
                    .iter()
                    .flat_map(|workflow| workflow.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "assurance",
                assurance.ready,
                assurance
                    .checks
                    .iter()
                    .flat_map(|check| check.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "excellence",
                excellence.excellent,
                excellence
                    .dimensions
                    .iter()
                    .flat_map(|dimension| dimension.evidence.iter().cloned())
                    .collect(),
            ),
        ];
        let evidence_continuous = stages.iter().all(|stage| !stage.evidence.is_empty());
        let integrated = lifecycle.complete
            && integration.integrated
            && coordination.synchronized
            && orchestration.orchestrated
            && assurance.ready
            && excellence.excellent
            && evidence_continuous;
        PlatformLifecycleIntegrationReport {
            stages,
            integrated,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if integrated {
                "Platform capabilities are integrated across the complete lifecycle.".into()
            } else {
                "Platform lifecycle integration requires review.".into()
            },
        }
    }
}

fn stage(id: &str, passed: bool, evidence: BTreeSet<String>) -> PlatformLifecycleStage {
    PlatformLifecycleStage {
        id: id.into(),
        passed,
        evidence,
        authority: "AOS Kernel".into(),
    }
}
