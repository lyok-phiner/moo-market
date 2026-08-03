use std::collections::BTreeSet;

use super::akg_platform_orchestration::{PlatformOrchestrationReport, PlatformWorkflow};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlatformAssuranceCheck {
    pub workflow_id: String,
    pub domain: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformAssuranceReport {
    pub checks: BTreeSet<PlatformAssuranceCheck>,
    pub ready: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct PlatformAssurance;

impl PlatformAssurance {
    pub fn verify(orchestration: &PlatformOrchestrationReport) -> PlatformAssuranceReport {
        let checks = orchestration
            .workflows
            .iter()
            .map(assurance_check)
            .collect::<BTreeSet<_>>();
        let evidence_continuous = orchestration.evidence_continuous
            && checks.iter().all(|check| !check.evidence.is_empty());
        let ready = orchestration.orchestrated
            && orchestration.deterministic
            && orchestration.read_only
            && evidence_continuous
            && checks.iter().all(|check| check.passed);
        PlatformAssuranceReport {
            checks,
            ready,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if ready {
                "Platform workflows are assurance-ready with continuous evidence.".into()
            } else {
                "Platform assurance requires governance review.".into()
            },
        }
    }
}

fn assurance_check(workflow: &PlatformWorkflow) -> PlatformAssuranceCheck {
    PlatformAssuranceCheck {
        workflow_id: workflow.id.clone(),
        domain: workflow.domain.clone(),
        passed: workflow.orchestrated && workflow.read_only,
        evidence: workflow.evidence.clone(),
        authority: "AOS Kernel".into(),
    }
}
