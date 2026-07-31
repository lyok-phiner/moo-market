use std::collections::BTreeSet;

use super::akg_lifecycle::{LifecycleReport, LifecycleStage};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlanningCheckpoint {
    pub stage: LifecycleStage,
    pub planned: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecyclePlanningReport {
    pub checkpoints: Vec<PlanningCheckpoint>,
    pub deterministic: bool,
    pub evidence_continuous: bool,
    pub ready: bool,
    pub summary: String,
}

pub struct LifecyclePlanning;

impl LifecyclePlanning {
    pub fn plan(lifecycle: &LifecycleReport) -> LifecyclePlanningReport {
        let checkpoints = lifecycle
            .checkpoints
            .iter()
            .map(|checkpoint| PlanningCheckpoint {
                stage: checkpoint.stage.clone(),
                planned: checkpoint.passed,
                evidence: checkpoint.evidence.clone(),
                authority: "AOS Kernel".into(),
            })
            .collect::<Vec<_>>();
        let deterministic = checkpoints
            .windows(2)
            .all(|window| window[0].stage < window[1].stage);
        let evidence_continuous = checkpoints
            .iter()
            .all(|checkpoint| !checkpoint.evidence.is_empty());
        let ready = lifecycle.complete && deterministic && evidence_continuous;
        LifecyclePlanningReport {
            checkpoints,
            deterministic,
            evidence_continuous,
            ready,
            summary: if ready {
                "Lifecycle planning is ready with continuous evidence coverage.".into()
            } else {
                "Lifecycle planning requires governance review.".into()
            },
        }
    }
}
