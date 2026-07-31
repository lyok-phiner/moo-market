use std::collections::BTreeSet;

use super::akg_lifecycle_coordination::{CoordinatedCheckpoint, LifecycleCoordinationReport};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LifecycleSlot {
    pub slot: u64,
    pub stage: super::akg_lifecycle::LifecycleStage,
    pub scheduled: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleSchedulingReport {
    pub slots: Vec<LifecycleSlot>,
    pub deterministic: bool,
    pub evidence_continuous: bool,
    pub ready: bool,
    pub summary: String,
}

pub struct LifecycleScheduling;

impl LifecycleScheduling {
    pub fn schedule(coordination: &LifecycleCoordinationReport) -> LifecycleSchedulingReport {
        let slots = coordination
            .checkpoints
            .iter()
            .map(|checkpoint| LifecycleSlot {
                slot: checkpoint.sequence,
                stage: checkpoint.stage.clone(),
                scheduled: checkpoint.synchronized,
                evidence: checkpoint.evidence.clone(),
                authority: "AOS Kernel".into(),
            })
            .collect::<Vec<_>>();
        let deterministic = coordination.synchronized
            && slots
                .windows(2)
                .all(|window| window[0].slot < window[1].slot);
        let evidence_continuous = slots.iter().all(|slot| !slot.evidence.is_empty());
        let ready = deterministic
            && coordination.evidence_continuous
            && evidence_continuous
            && slots.iter().all(|slot| slot.scheduled);
        LifecycleSchedulingReport {
            slots,
            deterministic,
            evidence_continuous,
            ready,
            summary: if ready {
                "Lifecycle checkpoints are scheduled deterministically with continuous evidence."
                    .into()
            } else {
                "Lifecycle scheduling requires governance review.".into()
            },
        }
    }
}

#[allow(dead_code)]
fn _checkpoint_slot(checkpoint: &CoordinatedCheckpoint) -> LifecycleSlot {
    LifecycleSlot {
        slot: checkpoint.sequence,
        stage: checkpoint.stage.clone(),
        scheduled: checkpoint.synchronized,
        evidence: checkpoint.evidence.clone(),
        authority: "AOS Kernel".into(),
    }
}
