use std::collections::BTreeSet;

use super::{akg_execution::ExecutionAssuranceReport, akg_scheduling::Schedule};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Observation {
    pub id: String,
    pub value: u64,
    pub status: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservabilityReport {
    pub observations: BTreeSet<Observation>,
    pub healthy: bool,
    pub summary: String,
}

pub struct OperationalObservability;

impl OperationalObservability {
    pub fn observe(
        schedule: &Schedule,
        assurance: &ExecutionAssuranceReport,
    ) -> ObservabilityReport {
        let evidence: BTreeSet<String> = assurance
            .checks
            .iter()
            .flat_map(|check| check.evidence.iter().cloned())
            .collect();
        let observations: BTreeSet<Observation> = [
            Observation {
                id: "observability.scheduled_steps".into(),
                value: schedule.steps.len() as u64,
                status: if schedule.deterministic {
                    "deterministic"
                } else {
                    "invalid"
                }
                .into(),
                evidence: evidence.clone(),
                authority: "AOS Kernel".into(),
            },
            Observation {
                id: "observability.execution_checks".into(),
                value: assurance.checks.len() as u64,
                status: if assurance.ready { "ready" } else { "blocked" }.into(),
                evidence,
                authority: "AOS Kernel".into(),
            },
        ]
        .into_iter()
        .collect();
        let healthy = schedule.deterministic
            && assurance.ready
            && observations
                .iter()
                .all(|observation| !observation.evidence.is_empty());
        ObservabilityReport {
            observations,
            healthy,
            summary: if healthy {
                "Operational workflows are healthy and observable.".into()
            } else {
                "Operational workflows require observability review.".into()
            },
        }
    }
}
