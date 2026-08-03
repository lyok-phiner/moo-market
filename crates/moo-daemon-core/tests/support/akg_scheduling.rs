use std::collections::BTreeSet;

use super::akg_coordination::{CoordinationReport, CoordinationStep};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScheduledStep {
    pub slot: u64,
    pub workflow: String,
    pub action: String,
    pub evidence: BTreeSet<String>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub steps: Vec<ScheduledStep>,
    pub deterministic: bool,
}

pub struct OperationalScheduling;

impl OperationalScheduling {
    pub fn schedule(coordination: &CoordinationReport) -> Schedule {
        let steps = coordination
            .steps
            .iter()
            .map(|step: &CoordinationStep| ScheduledStep {
                slot: step.order,
                workflow: step.workflow.clone(),
                action: step.action.clone(),
                evidence: step.evidence.clone(),
                read_only: step.read_only,
            })
            .collect();
        Schedule {
            steps,
            deterministic: coordination.synchronized,
        }
    }
}
