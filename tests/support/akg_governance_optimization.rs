use std::collections::BTreeSet;

use super::akg_governance_observability::GovernanceObservabilityReport;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceOptimizationRecommendation {
    pub id: String,
    pub action: String,
    pub priority: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernanceOptimizationReport {
    pub recommendations: BTreeSet<GovernanceOptimizationRecommendation>,
    pub ready: bool,
    pub advisory: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct GovernanceOptimization;

impl GovernanceOptimization {
    pub fn analyze(observability: &GovernanceObservabilityReport) -> GovernanceOptimizationReport {
        let evidence = observability
            .observations
            .iter()
            .flat_map(|observation| observation.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let mut recommendations = BTreeSet::new();
        if !observability.healthy {
            recommendations.insert(recommendation(
                "governance.optimization.observability",
                "review unhealthy governance observations",
                "high",
                evidence.clone(),
            ));
        }
        if !observability.evidence_continuous {
            recommendations.insert(recommendation(
                "governance.optimization.evidence",
                "restore governance evidence continuity",
                "high",
                evidence.clone(),
            ));
        }
        let ready = observability.healthy && observability.evidence_continuous;
        GovernanceOptimizationReport {
            recommendations,
            ready,
            advisory: true,
            evidence_continuous: !evidence.is_empty(),
            deterministic: true,
            read_only: true,
            summary: if ready {
                "Governance optimization found no mandatory improvement actions.".into()
            } else {
                "Governance optimization produced advisory improvement recommendations.".into()
            },
        }
    }
}

fn recommendation(
    id: &str,
    action: &str,
    priority: &str,
    evidence: BTreeSet<String>,
) -> GovernanceOptimizationRecommendation {
    GovernanceOptimizationRecommendation {
        id: id.into(),
        action: action.into(),
        priority: priority.into(),
        evidence,
        authority: "AOS Kernel".into(),
    }
}
