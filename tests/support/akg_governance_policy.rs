use std::collections::BTreeSet;

use super::akg_intelligence_governance::{GovernanceDecision, IntelligenceGovernanceReport};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernancePolicy {
    pub id: String,
    pub description: String,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PolicyEvaluation {
    pub policy: GovernancePolicy,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernancePolicyReport {
    pub evaluations: BTreeSet<PolicyEvaluation>,
    pub compliant: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub evidence_continuous: bool,
    pub summary: String,
}

pub struct GovernancePolicyServices;

impl GovernancePolicyServices {
    pub fn evaluate(governance: &IntelligenceGovernanceReport) -> GovernancePolicyReport {
        let evidence = governance
            .decisions
            .iter()
            .flat_map(|decision| decision.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let policies = [
            policy(
                "policy.lifecycle-complete",
                "accepted lifecycle governance requires lifecycle completion",
            ),
            policy(
                "policy.evidence-continuity",
                "governance decisions require continuous evidence",
            ),
            policy(
                "policy.read-only",
                "governance policy evaluation remains read-only",
            ),
            policy(
                "policy.kernel-authority",
                "governance decisions remain under AOS Kernel authority",
            ),
        ];
        let evaluations = policies
            .into_iter()
            .map(|policy| {
                let passed = match policy.id.as_str() {
                    "policy.lifecycle-complete" => governance.lifecycle_complete,
                    "policy.evidence-continuity" => governance.evidence_continuous,
                    "policy.read-only" => governance.read_only,
                    "policy.kernel-authority" => governance
                        .decisions
                        .iter()
                        .all(|decision| decision.authority == "AOS Kernel"),
                    _ => false,
                };
                PolicyEvaluation {
                    policy,
                    passed,
                    evidence: evidence.clone(),
                    authority: "AOS Kernel".into(),
                }
            })
            .collect::<BTreeSet<_>>();
        let evidence_continuous = !evidence.is_empty()
            && evaluations
                .iter()
                .all(|evaluation| !evaluation.evidence.is_empty());
        let compliant = governance.governed
            && governance.deterministic
            && governance.read_only
            && evidence_continuous
            && evaluations.iter().all(|evaluation| evaluation.passed);
        GovernancePolicyReport {
            evaluations,
            compliant,
            deterministic: true,
            read_only: true,
            evidence_continuous,
            summary: if compliant {
                "Governance policy evaluation is compliant and evidence-backed.".into()
            } else {
                "Governance policy evaluation requires review.".into()
            },
        }
    }
}

fn policy(id: &str, description: &str) -> GovernancePolicy {
    GovernancePolicy {
        id: id.into(),
        description: description.into(),
        authority: "AOS Kernel".into(),
    }
}

#[allow(dead_code)]
fn _decision_evidence(decision: &GovernanceDecision) -> BTreeSet<String> {
    decision.evidence.clone()
}
