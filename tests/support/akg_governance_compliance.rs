use std::collections::BTreeSet;

use super::akg_governance_policy::{GovernancePolicyReport, PolicyEvaluation};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ComplianceCheck {
    pub policy_id: String,
    pub compliant: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernanceComplianceReport {
    pub checks: BTreeSet<ComplianceCheck>,
    pub compliant: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub evidence_continuous: bool,
    pub summary: String,
}

pub struct GovernanceCompliance;

impl GovernanceCompliance {
    pub fn validate(policy: &GovernancePolicyReport) -> GovernanceComplianceReport {
        let checks = policy
            .evaluations
            .iter()
            .map(compliance_check)
            .collect::<BTreeSet<_>>();
        let evidence_continuous = checks.iter().all(|check| !check.evidence.is_empty());
        let compliant = policy.compliant
            && policy.deterministic
            && policy.read_only
            && policy.evidence_continuous
            && evidence_continuous
            && checks.iter().all(|check| check.compliant);
        GovernanceComplianceReport {
            checks,
            compliant,
            deterministic: true,
            read_only: true,
            evidence_continuous,
            summary: if compliant {
                "Governance compliance is verified with continuous evidence.".into()
            } else {
                "Governance compliance requires review.".into()
            },
        }
    }
}

fn compliance_check(evaluation: &PolicyEvaluation) -> ComplianceCheck {
    ComplianceCheck {
        policy_id: evaluation.policy.id.clone(),
        compliant: evaluation.passed,
        evidence: evaluation.evidence.clone(),
        authority: "AOS Kernel".into(),
    }
}
