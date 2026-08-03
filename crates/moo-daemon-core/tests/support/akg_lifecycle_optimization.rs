use std::collections::BTreeSet;

use super::akg_lifecycle_observability::LifecycleObservabilityReport;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LifecycleOptimizationRecommendation {
    pub id: String,
    pub action: String,
    pub priority: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleOptimizationReport {
    pub recommendations: BTreeSet<LifecycleOptimizationRecommendation>,
    pub ready: bool,
    pub advisory: bool,
    pub evidence_continuous: bool,
    pub summary: String,
}

pub struct LifecycleOptimization;

impl LifecycleOptimization {
    pub fn analyze(observability: &LifecycleObservabilityReport) -> LifecycleOptimizationReport {
        let evidence = observability
            .observations
            .iter()
            .flat_map(|observation| observation.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let mut recommendations = BTreeSet::new();
        if !observability.healthy {
            recommendations.insert(recommendation(
                "lifecycle.optimization.observability",
                "review unhealthy lifecycle observations",
                "high",
                evidence.clone(),
            ));
        }
        if !observability.evidence_continuous {
            recommendations.insert(recommendation(
                "lifecycle.optimization.evidence",
                "restore lifecycle evidence continuity",
                "high",
                evidence.clone(),
            ));
        }
        let ready = observability.healthy && observability.evidence_continuous;
        LifecycleOptimizationReport {
            recommendations,
            ready,
            advisory: true,
            evidence_continuous: !evidence.is_empty(),
            summary: if ready {
                "Lifecycle optimization found no mandatory improvement actions.".into()
            } else {
                "Lifecycle optimization produced advisory improvement recommendations.".into()
            },
        }
    }
}

fn recommendation(
    id: &str,
    action: &str,
    priority: &str,
    evidence: BTreeSet<String>,
) -> LifecycleOptimizationRecommendation {
    LifecycleOptimizationRecommendation {
        id: id.into(),
        action: action.into(),
        priority: priority.into(),
        evidence,
        authority: "AOS Kernel".into(),
    }
}
