use std::collections::BTreeSet;

use super::akg_unified_orchestration::{UnifiedOrchestrationReport, UnifiedWorkflow};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnifiedAssuranceCheck {
    pub workflow_id: String,
    pub service_id: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedAssuranceReport {
    pub checks: BTreeSet<UnifiedAssuranceCheck>,
    pub ready: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct UnifiedServiceAssurance;

impl UnifiedServiceAssurance {
    pub fn verify(orchestration: &UnifiedOrchestrationReport) -> UnifiedAssuranceReport {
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
        UnifiedAssuranceReport {
            checks,
            ready,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if ready {
                "Unified services are assurance-ready with continuous evidence.".into()
            } else {
                "Unified service assurance requires review.".into()
            },
        }
    }
}

fn assurance_check(workflow: &UnifiedWorkflow) -> UnifiedAssuranceCheck {
    UnifiedAssuranceCheck {
        workflow_id: workflow.service_id.clone(),
        service_id: workflow.service_id.clone(),
        passed: workflow.orchestrated && workflow.read_only,
        evidence: workflow.evidence.clone(),
        authority: "AOS Kernel".into(),
    }
}
