use std::collections::BTreeSet;

use super::{
    akg_platform_assurance::PlatformAssuranceReport,
    akg_platform_integration::PlatformIntegrationReport,
    akg_platform_orchestration::PlatformOrchestrationReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlatformExcellenceDimension {
    pub id: String,
    pub score: u8,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformExcellenceReport {
    pub dimensions: BTreeSet<PlatformExcellenceDimension>,
    pub score: u8,
    pub excellent: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct PlatformExcellence;

impl PlatformExcellence {
    pub fn evaluate(
        integration: &PlatformIntegrationReport,
        orchestration: &PlatformOrchestrationReport,
        assurance: &PlatformAssuranceReport,
    ) -> PlatformExcellenceReport {
        let dimensions = [
            dimension(
                "excellence.integration",
                integration.integrated,
                integration
                    .domains
                    .iter()
                    .flat_map(|domain| domain.evidence.iter().cloned())
                    .collect(),
            ),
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
        PlatformExcellenceReport {
            dimensions,
            score,
            excellent,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if excellent {
                "Platform excellence is established with complete evidence coverage.".into()
            } else {
                "Platform excellence requires improvement.".into()
            },
        }
    }
}

fn dimension(id: &str, passed: bool, evidence: BTreeSet<String>) -> PlatformExcellenceDimension {
    PlatformExcellenceDimension {
        id: id.into(),
        score: if passed { 100 } else { 0 },
        evidence,
        authority: "AOS Kernel".into(),
    }
}
