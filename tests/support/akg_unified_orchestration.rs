use std::collections::BTreeSet;

use super::akg_unified_discovery::UnifiedDiscoveryReport;
use super::akg_unified_services::UnifiedService;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedWorkflow {
    pub sequence: u64,
    pub service_id: String,
    pub domain: String,
    pub steps: Vec<String>,
    pub evidence: BTreeSet<String>,
    pub orchestrated: bool,
    pub authority: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedOrchestrationReport {
    pub workflows: Vec<UnifiedWorkflow>,
    pub orchestrated: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct UnifiedServiceOrchestration;

impl UnifiedServiceOrchestration {
    pub fn orchestrate(discovery: &UnifiedDiscoveryReport) -> UnifiedOrchestrationReport {
        let workflows = discovery
            .matches
            .iter()
            .enumerate()
            .map(|(index, service)| workflow(index as u64 + 1, service))
            .collect::<Vec<_>>();
        let ordered = workflows
            .windows(2)
            .all(|window| window[0].sequence < window[1].sequence);
        let evidence_continuous = discovery.evidence_continuous
            && workflows
                .iter()
                .all(|workflow| !workflow.evidence.is_empty());
        let orchestrated = ordered
            && evidence_continuous
            && workflows
                .iter()
                .all(|workflow| workflow.orchestrated && workflow.read_only);
        UnifiedOrchestrationReport {
            workflows,
            orchestrated,
            evidence_continuous,
            deterministic: discovery.deterministic,
            read_only: true,
            summary: if orchestrated {
                "Unified services are orchestrated deterministically with continuous evidence."
                    .into()
            } else {
                "Unified service orchestration requires review.".into()
            },
        }
    }
}

fn workflow(sequence: u64, service: &UnifiedService) -> UnifiedWorkflow {
    UnifiedWorkflow {
        sequence,
        service_id: service.id.clone(),
        domain: service.domain.clone(),
        steps: vec![
            format!("discover-{}", service.domain),
            format!("coordinate-{}", service.domain),
            format!("report-{}", service.domain),
        ],
        evidence: service.evidence.clone(),
        orchestrated: service.passed,
        authority: "AOS Kernel".into(),
        read_only: service.read_only,
    }
}
