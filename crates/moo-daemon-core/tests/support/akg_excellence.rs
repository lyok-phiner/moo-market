use std::collections::BTreeSet;

use super::{
    akg_coordination::CoordinationReport, akg_execution::ExecutionAssuranceReport,
    akg_observability::ObservabilityReport, akg_optimization::OptimizationReport,
    akg_scheduling::Schedule,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExcellenceDimension {
    pub id: String,
    pub score: u8,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcellenceReport {
    pub score: u8,
    pub dimensions: BTreeSet<ExcellenceDimension>,
    pub excellent: bool,
    pub summary: String,
}

pub struct OperationalExcellence;

impl OperationalExcellence {
    pub fn evaluate(
        schedule: &Schedule,
        coordination: &CoordinationReport,
        assurance: &ExecutionAssuranceReport,
        observability: &ObservabilityReport,
        optimization: &OptimizationReport,
    ) -> ExcellenceReport {
        let dimensions = [
            dimension(
                "excellence.coordination",
                coordination.synchronized,
                coordination
                    .steps
                    .iter()
                    .flat_map(|step| step.evidence.iter().cloned())
                    .collect(),
            ),
            dimension(
                "excellence.scheduling",
                schedule.deterministic,
                schedule
                    .steps
                    .iter()
                    .flat_map(|step| step.evidence.iter().cloned())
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
                optimization.ready && optimization.recommendations.is_empty(),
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
        let excellent = score == 100
            && dimensions
                .iter()
                .all(|dimension| !dimension.evidence.is_empty());
        ExcellenceReport {
            score,
            dimensions,
            excellent,
            summary: if excellent {
                "Operational excellence is established with complete evidence coverage.".into()
            } else {
                "Operational excellence requires improvement.".into()
            },
        }
    }
}

fn dimension(id: &str, passed: bool, evidence: BTreeSet<String>) -> ExcellenceDimension {
    ExcellenceDimension {
        id: id.into(),
        score: if passed { 100 } else { 0 },
        evidence,
        authority: "AOS Kernel".into(),
    }
}
