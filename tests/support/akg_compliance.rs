use std::collections::BTreeSet;

use super::{
    akg_ecosystem_governance::{EcosystemGovernanceReport, EcosystemGovernanceServices},
    akg_ecosystem_model::EcosystemArchitecture,
    akg_federation::FederationResult,
    akg_trust::TrustReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ComplianceCheck {
    pub id: String,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomatedComplianceReport {
    pub checks: BTreeSet<ComplianceCheck>,
    pub compliant: bool,
}

pub struct ComplianceAutomation;

impl ComplianceAutomation {
    pub fn evaluate(
        architecture: &EcosystemArchitecture,
        federation: &FederationResult,
        trust: &TrustReport,
    ) -> AutomatedComplianceReport {
        let governance = EcosystemGovernanceServices::evaluate(architecture, trust);
        let checks = [
            check(
                "compliance.collaboration",
                governance.compliant,
                &governance,
            ),
            check("compliance.federation", federation.compatible, &governance),
            check("compliance.trust", trust.accepted, &governance),
        ]
        .into_iter()
        .collect::<BTreeSet<_>>();
        AutomatedComplianceReport {
            compliant: checks.iter().all(|check| check.passed),
            checks,
        }
    }
}

fn check(id: &str, passed: bool, governance: &EcosystemGovernanceReport) -> ComplianceCheck {
    let evidence = governance
        .findings
        .iter()
        .flat_map(|finding| finding.evidence.iter().cloned())
        .collect();
    ComplianceCheck {
        id: id.into(),
        passed,
        evidence,
        authority: "AOS Kernel".into(),
    }
}
