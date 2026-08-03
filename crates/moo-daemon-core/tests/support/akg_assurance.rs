use std::collections::BTreeSet;

use super::{
    akg_collaboration::CollaborationResult, akg_compliance::AutomatedComplianceReport,
    akg_ecosystem_governance::EcosystemGovernanceReport, akg_federation::FederationResult,
    akg_trust::TrustReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AssuranceCheck {
    pub id: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationalAssuranceReport {
    pub ready: bool,
    pub checks: BTreeSet<AssuranceCheck>,
    pub summary: String,
}

pub struct OperationalAssurance;

impl OperationalAssurance {
    pub fn evaluate(
        collaboration: &CollaborationResult,
        federation: &FederationResult,
        trust: &TrustReport,
        governance: &EcosystemGovernanceReport,
        compliance: &AutomatedComplianceReport,
    ) -> OperationalAssuranceReport {
        let checks = [
            check(
                "assurance.collaboration",
                collaboration.compatible,
                collaboration
                    .exchanges
                    .iter()
                    .flat_map(|e| e.references.iter().cloned())
                    .collect(),
            ),
            check(
                "assurance.federation",
                federation.compatible,
                federation
                    .contracts
                    .iter()
                    .flat_map(|c| c.shared_evidence.iter().cloned())
                    .collect(),
            ),
            check(
                "assurance.trust",
                trust.accepted,
                trust
                    .assessments
                    .iter()
                    .flat_map(|a| a.evidence.iter().cloned())
                    .collect(),
            ),
            check(
                "assurance.governance",
                governance.compliant,
                governance
                    .findings
                    .iter()
                    .flat_map(|f| f.evidence.iter().cloned())
                    .collect(),
            ),
            check(
                "assurance.compliance",
                compliance.compliant,
                compliance
                    .checks
                    .iter()
                    .flat_map(|c| c.evidence.iter().cloned())
                    .collect(),
            ),
        ]
        .into_iter()
        .collect::<BTreeSet<_>>();
        let ready = checks
            .iter()
            .all(|check| check.passed && !check.evidence.is_empty());
        OperationalAssuranceReport {
            ready,
            checks,
            summary: if ready {
                "Ecosystem operational readiness is assured.".into()
            } else {
                "Ecosystem operational readiness requires remediation.".into()
            },
        }
    }
}

fn check(id: &str, passed: bool, evidence: BTreeSet<String>) -> AssuranceCheck {
    AssuranceCheck {
        id: id.into(),
        passed,
        evidence,
        authority: "AOS Kernel".into(),
    }
}
