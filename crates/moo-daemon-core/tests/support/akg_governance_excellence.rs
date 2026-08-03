use std::collections::BTreeSet;

use super::{
    akg_governance_compliance::GovernanceComplianceReport,
    akg_governance_observability::GovernanceObservabilityReport,
    akg_governance_optimization::GovernanceOptimizationReport,
    akg_governance_policy::GovernancePolicyReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceExcellenceDimension {
    pub id: String,
    pub score: u8,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernanceExcellenceReport {
    pub dimensions: BTreeSet<GovernanceExcellenceDimension>,
    pub score: u8,
    pub excellent: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub evidence_continuous: bool,
    pub summary: String,
}

pub struct GovernanceExcellence;

impl GovernanceExcellence {
    pub fn evaluate(
        policy: &GovernancePolicyReport,
        compliance: &GovernanceComplianceReport,
        observability: &GovernanceObservabilityReport,
        optimization: &GovernanceOptimizationReport,
    ) -> GovernanceExcellenceReport {
        let dimensions = [
            dimension(
                "excellence.policy",
                policy.compliant,
                policy
                    .evaluations
                    .iter()
                    .flat_map(|evaluation| evaluation.evidence.iter().cloned())
                    .collect(),
            ),
            dimension(
                "excellence.compliance",
                compliance.compliant,
                compliance
                    .checks
                    .iter()
                    .flat_map(|check| check.evidence.iter().cloned())
                    .collect(),
            ),
            dimension(
                "excellence.observability",
                observability.healthy,
                observability
                    .observations
                    .iter()
                    .flat_map(|observation| observation.evidence.iter().cloned())
                    .collect(),
            ),
            dimension(
                "excellence.optimization",
                optimization.ready && optimization.advisory,
                if optimization.recommendations.is_empty() {
                    observability
                        .observations
                        .iter()
                        .flat_map(|observation| observation.evidence.iter().cloned())
                        .collect()
                } else {
                    optimization
                        .recommendations
                        .iter()
                        .flat_map(|recommendation| recommendation.evidence.iter().cloned())
                        .collect()
                },
            ),
        ]
        .into_iter()
        .collect::<BTreeSet<_>>();
        let score = (dimensions
            .iter()
            .map(|dimension| u16::from(dimension.score))
            .sum::<u16>()
            / dimensions.len() as u16) as u8;
        let evidence_continuous = dimensions
            .iter()
            .all(|dimension| !dimension.evidence.is_empty());
        let excellent = score == 100 && evidence_continuous;
        GovernanceExcellenceReport {
            dimensions,
            score,
            excellent,
            deterministic: true,
            read_only: true,
            evidence_continuous,
            summary: if excellent {
                "Governance excellence is established with complete evidence coverage.".into()
            } else {
                "Governance excellence requires improvement.".into()
            },
        }
    }
}

fn dimension(id: &str, passed: bool, evidence: BTreeSet<String>) -> GovernanceExcellenceDimension {
    GovernanceExcellenceDimension {
        id: id.into(),
        score: if passed { 100 } else { 0 },
        evidence,
        authority: "AOS Kernel".into(),
    }
}
