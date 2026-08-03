use std::collections::BTreeSet;

use super::akg_governance_compliance::GovernanceComplianceReport;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceObservation {
    pub id: String,
    pub value: u64,
    pub status: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernanceObservabilityReport {
    pub observations: BTreeSet<GovernanceObservation>,
    pub healthy: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct GovernanceObservability;

impl GovernanceObservability {
    pub fn observe(compliance: &GovernanceComplianceReport) -> GovernanceObservabilityReport {
        let evidence = compliance
            .checks
            .iter()
            .flat_map(|check| check.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let observations = BTreeSet::from([
            GovernanceObservation {
                id: "governance.observability.checks".into(),
                value: compliance.checks.len() as u64,
                status: if compliance.compliant {
                    "compliant"
                } else {
                    "review"
                }
                .into(),
                evidence: evidence.clone(),
                authority: "AOS Kernel".into(),
            },
            GovernanceObservation {
                id: "governance.observability.evidence".into(),
                value: evidence.len() as u64,
                status: if compliance.evidence_continuous {
                    "continuous"
                } else {
                    "incomplete"
                }
                .into(),
                evidence,
                authority: "AOS Kernel".into(),
            },
        ]);
        let healthy = compliance.compliant
            && compliance.evidence_continuous
            && observations
                .iter()
                .all(|observation| !observation.evidence.is_empty());
        GovernanceObservabilityReport {
            observations,
            healthy,
            evidence_continuous: healthy,
            deterministic: true,
            read_only: true,
            summary: if healthy {
                "Governance observability is healthy with continuous evidence coverage.".into()
            } else {
                "Governance observability requires review.".into()
            },
        }
    }
}
