use std::collections::BTreeSet;

use super::akg_platform_coordination::{PlatformCoordinationReport, PlatformCoordinationStep};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlatformWorkflow {
    pub id: String,
    pub sequence: u64,
    pub domain: String,
    pub steps: Vec<String>,
    pub evidence: BTreeSet<String>,
    pub orchestrated: bool,
    pub authority: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformOrchestrationReport {
    pub workflows: Vec<PlatformWorkflow>,
    pub orchestrated: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct PlatformOrchestration;

impl PlatformOrchestration {
    pub fn orchestrate(coordination: &PlatformCoordinationReport) -> PlatformOrchestrationReport {
        let workflows = coordination.steps.iter().map(workflow).collect::<Vec<_>>();
        let ordered = workflows
            .windows(2)
            .all(|window| window[0].sequence < window[1].sequence);
        let evidence_continuous = coordination.evidence_continuous
            && workflows
                .iter()
                .all(|workflow| !workflow.evidence.is_empty());
        let orchestrated = coordination.synchronized
            && ordered
            && evidence_continuous
            && workflows
                .iter()
                .all(|workflow| workflow.orchestrated && workflow.read_only);
        PlatformOrchestrationReport {
            workflows,
            orchestrated,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if orchestrated {
                "Platform workflows are orchestrated deterministically with continuous evidence."
                    .into()
            } else {
                "Platform orchestration requires governance review.".into()
            },
        }
    }
}

fn workflow(step: &PlatformCoordinationStep) -> PlatformWorkflow {
    PlatformWorkflow {
        id: format!("workflow.{}", step.domain),
        sequence: step.sequence,
        domain: step.domain.clone(),
        steps: vec![
            format!("observe-{}", step.domain),
            format!("coordinate-{}", step.domain),
            format!("report-{}", step.domain),
        ],
        evidence: step.evidence.clone(),
        orchestrated: step.synchronized,
        authority: "AOS Kernel".into(),
        read_only: step.read_only,
    }
}
