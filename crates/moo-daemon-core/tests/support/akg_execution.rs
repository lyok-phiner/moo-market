use std::collections::BTreeSet;

use super::akg_scheduling::{Schedule, ScheduledStep};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExecutionCheck {
    pub slot: u64,
    pub workflow: String,
    pub ready: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionAssuranceReport {
    pub ready: bool,
    pub checks: Vec<ExecutionCheck>,
    pub summary: String,
}

pub struct ExecutionAssurance;

impl ExecutionAssurance {
    pub fn verify(schedule: &Schedule) -> ExecutionAssuranceReport {
        let checks = schedule.steps.iter().map(check).collect::<Vec<_>>();
        let ready = schedule.deterministic
            && checks.windows(2).all(|steps| steps[0].slot < steps[1].slot)
            && checks.iter().all(|check| check.ready);
        ExecutionAssuranceReport {
            ready,
            checks,
            summary: if ready {
                "Scheduled workflows are ready for governed execution.".into()
            } else {
                "Scheduled workflows require assurance remediation.".into()
            },
        }
    }
}

fn check(step: &ScheduledStep) -> ExecutionCheck {
    ExecutionCheck {
        slot: step.slot,
        workflow: step.workflow.clone(),
        ready: step.read_only && !step.evidence.is_empty(),
        evidence: step.evidence.clone(),
        authority: "AOS Kernel".into(),
    }
}
