use std::collections::BTreeSet;

use super::akg_lifecycle_assurance::LifecycleAssuranceReport;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LifecycleObservation {
    pub id: String,
    pub value: u64,
    pub status: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleObservabilityReport {
    pub observations: BTreeSet<LifecycleObservation>,
    pub healthy: bool,
    pub evidence_continuous: bool,
    pub summary: String,
}

pub struct LifecycleObservability;

impl LifecycleObservability {
    pub fn observe(assurance: &LifecycleAssuranceReport) -> LifecycleObservabilityReport {
        let evidence = assurance
            .checks
            .iter()
            .flat_map(|check| check.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let observations = BTreeSet::from([
            LifecycleObservation {
                id: "lifecycle.observability.checks".into(),
                value: assurance.checks.len() as u64,
                status: if assurance.ready { "ready" } else { "blocked" }.into(),
                evidence: evidence.clone(),
                authority: "AOS Kernel".into(),
            },
            LifecycleObservation {
                id: "lifecycle.observability.evidence".into(),
                value: evidence.len() as u64,
                status: if assurance.evidence_continuous {
                    "continuous"
                } else {
                    "incomplete"
                }
                .into(),
                evidence,
                authority: "AOS Kernel".into(),
            },
        ]);
        let healthy = assurance.ready
            && assurance.evidence_continuous
            && observations
                .iter()
                .all(|observation| !observation.evidence.is_empty());
        LifecycleObservabilityReport {
            observations,
            healthy,
            evidence_continuous: healthy,
            summary: if healthy {
                "Lifecycle observability is healthy with continuous evidence coverage.".into()
            } else {
                "Lifecycle observability requires governance review.".into()
            },
        }
    }
}
