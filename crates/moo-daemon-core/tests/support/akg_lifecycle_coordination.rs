use std::collections::BTreeSet;

use super::akg_lifecycle_planning::{LifecyclePlanningReport, PlanningCheckpoint};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CoordinatedCheckpoint {
    pub sequence: u64,
    pub stage: super::akg_lifecycle::LifecycleStage,
    pub synchronized: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleCoordinationReport {
    pub checkpoints: Vec<CoordinatedCheckpoint>,
    pub synchronized: bool,
    pub evidence_continuous: bool,
    pub summary: String,
}

pub struct LifecycleCoordination;

impl LifecycleCoordination {
    pub fn coordinate(planning: &LifecyclePlanningReport) -> LifecycleCoordinationReport {
        let checkpoints = planning
            .checkpoints
            .iter()
            .enumerate()
            .map(|(index, checkpoint)| coordinate_checkpoint(index as u64 + 1, checkpoint))
            .collect::<Vec<_>>();
        let synchronized = planning.ready
            && checkpoints
                .windows(2)
                .all(|window| window[0].sequence < window[1].sequence)
            && checkpoints.iter().all(|checkpoint| checkpoint.synchronized);
        let evidence_continuous = checkpoints
            .iter()
            .all(|checkpoint| !checkpoint.evidence.is_empty());
        LifecycleCoordinationReport {
            checkpoints,
            synchronized,
            evidence_continuous,
            summary: if synchronized && evidence_continuous {
                "Lifecycle checkpoints are synchronized with continuous evidence.".into()
            } else {
                "Lifecycle coordination requires governance review.".into()
            },
        }
    }
}

fn coordinate_checkpoint(sequence: u64, checkpoint: &PlanningCheckpoint) -> CoordinatedCheckpoint {
    CoordinatedCheckpoint {
        sequence,
        stage: checkpoint.stage.clone(),
        synchronized: checkpoint.planned,
        evidence: checkpoint.evidence.clone(),
        authority: "AOS Kernel".into(),
    }
}
