use std::collections::BTreeSet;

use super::akg_lifecycle_scheduling::{LifecycleSchedulingReport, LifecycleSlot};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LifecycleAssuranceCheck {
    pub slot: u64,
    pub stage: super::akg_lifecycle::LifecycleStage,
    pub ready: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleAssuranceReport {
    pub checks: Vec<LifecycleAssuranceCheck>,
    pub ready: bool,
    pub evidence_continuous: bool,
    pub summary: String,
}

pub struct LifecycleAssurance;

impl LifecycleAssurance {
    pub fn verify(scheduling: &LifecycleSchedulingReport) -> LifecycleAssuranceReport {
        let checks = scheduling
            .slots
            .iter()
            .map(assurance_check)
            .collect::<Vec<_>>();
        let ordered = checks
            .windows(2)
            .all(|window| window[0].slot < window[1].slot);
        let evidence_continuous = checks.iter().all(|check| !check.evidence.is_empty());
        let ready = scheduling.ready
            && scheduling.deterministic
            && ordered
            && evidence_continuous
            && checks.iter().all(|check| check.ready);
        LifecycleAssuranceReport {
            checks,
            ready,
            evidence_continuous,
            summary: if ready {
                "Lifecycle slots are assurance-ready with continuous evidence.".into()
            } else {
                "Lifecycle assurance requires governance review.".into()
            },
        }
    }
}

fn assurance_check(slot: &LifecycleSlot) -> LifecycleAssuranceCheck {
    LifecycleAssuranceCheck {
        slot: slot.slot,
        stage: slot.stage.clone(),
        ready: slot.scheduled && !slot.evidence.is_empty(),
        evidence: slot.evidence.clone(),
        authority: "AOS Kernel".into(),
    }
}
