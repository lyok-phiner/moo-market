use std::collections::BTreeSet;

use super::{akg_execution::ExecutionAssuranceReport, akg_observability::ObservabilityReport};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OptimizationRecommendation {
    pub id: String,
    pub action: String,
    pub priority: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizationReport {
    pub recommendations: BTreeSet<OptimizationRecommendation>,
    pub ready: bool,
}

pub struct OperationalOptimization;

impl OperationalOptimization {
    pub fn analyze(
        observability: &ObservabilityReport,
        assurance: &ExecutionAssuranceReport,
    ) -> OptimizationReport {
        let evidence = observability
            .observations
            .iter()
            .flat_map(|observation| observation.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let mut recommendations = BTreeSet::new();
        if !observability.healthy {
            recommendations.insert(recommendation(
                "optimization.observability",
                "review unhealthy operational observations",
                "high",
                evidence.clone(),
            ));
        }
        if !assurance.ready {
            recommendations.insert(recommendation(
                "optimization.execution",
                "repair execution readiness before scheduling",
                "critical",
                evidence.clone(),
            ));
        }
        OptimizationReport {
            ready: observability.healthy && assurance.ready,
            recommendations,
        }
    }
}

fn recommendation(
    id: &str,
    action: &str,
    priority: &str,
    evidence: BTreeSet<String>,
) -> OptimizationRecommendation {
    OptimizationRecommendation {
        id: id.into(),
        action: action.into(),
        priority: priority.into(),
        evidence,
        authority: "AOS Kernel".into(),
    }
}
