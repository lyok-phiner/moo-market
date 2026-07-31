use std::collections::BTreeSet;

use super::{
    akg_assurance::{OperationalAssurance, OperationalAssuranceReport},
    akg_collaboration::CollaborationResult,
    akg_compliance::AutomatedComplianceReport,
    akg_ecosystem_governance::EcosystemGovernanceReport,
    akg_ecosystem_model::EcosystemArchitecture,
    akg_federation::FederationResult,
    akg_trust::TrustReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OperationalWorkflow {
    pub id: String,
    pub steps: Vec<String>,
    pub evidence: BTreeSet<String>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationsReport {
    pub assurance: OperationalAssuranceReport,
    pub workflows: BTreeSet<OperationalWorkflow>,
    pub deterministic: bool,
}

pub struct OperationsServices;

impl OperationsServices {
    pub fn orchestrate(
        architecture: &EcosystemArchitecture,
        collaboration: &CollaborationResult,
        federation: &FederationResult,
        trust: &TrustReport,
        governance: &EcosystemGovernanceReport,
        compliance: &AutomatedComplianceReport,
    ) -> OperationsReport {
        let assurance = OperationalAssurance::evaluate(
            collaboration,
            federation,
            trust,
            governance,
            compliance,
        );
        let evidence: BTreeSet<String> = assurance
            .checks
            .iter()
            .flat_map(|check| check.evidence.iter().cloned())
            .collect();
        let workflows = [
            workflow(
                "operations.evaluate",
                vec![
                    "collect-evidence".into(),
                    "evaluate-assurance".into(),
                    "publish-readiness".into(),
                ],
                evidence.clone(),
            ),
            workflow(
                "operations.observe",
                vec![
                    "observe-compliance".into(),
                    "observe-trust".into(),
                    "observe-federation".into(),
                ],
                evidence,
            ),
        ]
        .into_iter()
        .collect();
        let _ = architecture;
        OperationsReport {
            assurance,
            workflows,
            deterministic: true,
        }
    }
}

fn workflow(id: &str, steps: Vec<String>, evidence: BTreeSet<String>) -> OperationalWorkflow {
    OperationalWorkflow {
        id: id.into(),
        steps,
        evidence,
        read_only: true,
    }
}
