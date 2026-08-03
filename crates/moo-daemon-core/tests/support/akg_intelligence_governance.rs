use std::collections::BTreeSet;

use super::{
    akg_lifecycle::LifecycleReport, akg_lifecycle_optimization::LifecycleOptimizationReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceDecision {
    pub id: String,
    pub status: String,
    pub subject: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntelligenceGovernanceReport {
    pub decisions: BTreeSet<GovernanceDecision>,
    pub lifecycle_complete: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub governed: bool,
    pub summary: String,
}

pub struct ArchitectureIntelligenceGovernance;

impl ArchitectureIntelligenceGovernance {
    pub fn evaluate(
        lifecycle: &LifecycleReport,
        optimization: &LifecycleOptimizationReport,
    ) -> IntelligenceGovernanceReport {
        let lifecycle_evidence = lifecycle
            .checkpoints
            .iter()
            .flat_map(|checkpoint| checkpoint.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let optimization_evidence = optimization
            .recommendations
            .iter()
            .flat_map(|recommendation| recommendation.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let evidence = if optimization_evidence.is_empty() {
            lifecycle_evidence.clone()
        } else {
            optimization_evidence
        };
        let mut decisions = BTreeSet::new();
        decisions.insert(GovernanceDecision {
            id: "governance.lifecycle".into(),
            status: if lifecycle.complete {
                "accepted"
            } else {
                "review"
            }
            .into(),
            subject: "architecture-intelligence-lifecycle".into(),
            evidence: lifecycle_evidence,
            authority: "AOS Kernel".into(),
        });
        decisions.insert(GovernanceDecision {
            id: "governance.optimization".into(),
            status: if optimization.ready {
                "advisory-clear"
            } else {
                "advisory-review"
            }
            .into(),
            subject: "lifecycle-optimization".into(),
            evidence,
            authority: "AOS Kernel".into(),
        });
        let evidence_continuous = decisions
            .iter()
            .all(|decision| !decision.evidence.is_empty());
        let governed = lifecycle.complete
            && optimization.advisory
            && optimization.evidence_continuous
            && evidence_continuous;
        IntelligenceGovernanceReport {
            decisions,
            lifecycle_complete: lifecycle.complete,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            governed,
            summary: if governed {
                "Architecture Intelligence governance is complete and evidence-backed.".into()
            } else {
                "Architecture Intelligence governance requires review.".into()
            },
        }
    }
}
