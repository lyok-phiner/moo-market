use std::collections::BTreeSet;

use super::{
    akg_governance_compliance::GovernanceComplianceReport,
    akg_governance_excellence::GovernanceExcellenceReport,
    akg_governance_observability::GovernanceObservabilityReport,
    akg_governance_optimization::GovernanceOptimizationReport,
    akg_governance_policy::GovernancePolicyReport, akg_lifecycle::LifecycleReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceLifecycleStage {
    pub id: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernanceLifecycleIntegrationReport {
    pub stages: Vec<GovernanceLifecycleStage>,
    pub integrated: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct GovernanceLifecycleIntegration;

impl GovernanceLifecycleIntegration {
    pub fn integrate(
        lifecycle: &LifecycleReport,
        policy: &GovernancePolicyReport,
        compliance: &GovernanceComplianceReport,
        observability: &GovernanceObservabilityReport,
        optimization: &GovernanceOptimizationReport,
        excellence: &GovernanceExcellenceReport,
    ) -> GovernanceLifecycleIntegrationReport {
        let stages = vec![
            stage(
                "lifecycle",
                lifecycle.complete,
                lifecycle
                    .checkpoints
                    .iter()
                    .flat_map(|checkpoint| checkpoint.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "policy",
                policy.compliant,
                policy
                    .evaluations
                    .iter()
                    .flat_map(|evaluation| evaluation.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "compliance",
                compliance.compliant,
                compliance
                    .checks
                    .iter()
                    .flat_map(|check| check.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "observability",
                observability.healthy,
                observability
                    .observations
                    .iter()
                    .flat_map(|observation| observation.evidence.iter().cloned())
                    .collect(),
            ),
            stage(
                "optimization",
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
            stage(
                "excellence",
                excellence.excellent,
                excellence
                    .dimensions
                    .iter()
                    .flat_map(|dimension| dimension.evidence.iter().cloned())
                    .collect(),
            ),
        ];
        let evidence_continuous = stages.iter().all(|stage| !stage.evidence.is_empty());
        let integrated = lifecycle.complete
            && policy.compliant
            && compliance.compliant
            && observability.healthy
            && optimization.ready
            && excellence.excellent
            && evidence_continuous;
        GovernanceLifecycleIntegrationReport {
            stages,
            integrated,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if integrated {
                "Governance is integrated across the complete Architecture Intelligence lifecycle."
                    .into()
            } else {
                "Governance lifecycle integration requires review.".into()
            },
        }
    }
}

fn stage(id: &str, passed: bool, evidence: BTreeSet<String>) -> GovernanceLifecycleStage {
    GovernanceLifecycleStage {
        id: id.into(),
        passed,
        evidence,
        authority: "AOS Kernel".into(),
    }
}
