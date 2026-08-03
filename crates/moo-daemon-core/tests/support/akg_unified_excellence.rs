use std::collections::BTreeSet;

use super::{
    akg_unified_assurance::UnifiedAssuranceReport,
    akg_unified_orchestration::UnifiedOrchestrationReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnifiedExcellenceDimension {
    pub id: String,
    pub score: u8,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedExcellenceReport {
    pub dimensions: BTreeSet<UnifiedExcellenceDimension>,
    pub score: u8,
    pub excellent: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct UnifiedServiceExcellence;

impl UnifiedServiceExcellence {
    pub fn evaluate(
        orchestration: &UnifiedOrchestrationReport,
        assurance: &UnifiedAssuranceReport,
    ) -> UnifiedExcellenceReport {
        let dimensions = [
            dimension(
                "excellence.orchestration",
                orchestration.orchestrated,
                orchestration
                    .workflows
                    .iter()
                    .flat_map(|workflow| workflow.evidence.iter().cloned())
                    .collect(),
            ),
            dimension(
                "excellence.assurance",
                assurance.ready,
                assurance
                    .checks
                    .iter()
                    .flat_map(|check| check.evidence.iter().cloned())
                    .collect(),
            ),
        ]
        .into_iter()
        .collect::<BTreeSet<_>>();
        let evidence_continuous = dimensions
            .iter()
            .all(|dimension| !dimension.evidence.is_empty());
        let score = (dimensions
            .iter()
            .map(|dimension| u16::from(dimension.score))
            .sum::<u16>()
            / dimensions.len() as u16) as u8;
        let excellent = score == 100 && evidence_continuous;
        UnifiedExcellenceReport {
            dimensions,
            score,
            excellent,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if excellent {
                "Unified service excellence is established with complete evidence coverage.".into()
            } else {
                "Unified service excellence requires improvement.".into()
            },
        }
    }
}

fn dimension(id: &str, passed: bool, evidence: BTreeSet<String>) -> UnifiedExcellenceDimension {
    UnifiedExcellenceDimension {
        id: id.into(),
        score: if passed { 100 } else { 0 },
        evidence,
        authority: "AOS Kernel".into(),
    }
}
