use std::collections::BTreeSet;

use super::{
    akg_ecosystem_model::EcosystemArchitecture,
    akg_trust::{TrustLevel, TrustReport},
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceFinding {
    pub subject: String,
    pub compliant: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcosystemGovernanceReport {
    pub findings: BTreeSet<GovernanceFinding>,
    pub compliant: bool,
}

pub struct EcosystemGovernanceServices;

impl EcosystemGovernanceServices {
    pub fn evaluate(
        architecture: &EcosystemArchitecture,
        trust: &TrustReport,
    ) -> EcosystemGovernanceReport {
        let findings = architecture
            .participants
            .iter()
            .map(|participant| {
                let assessment = trust
                    .assessments
                    .iter()
                    .find(|assessment| assessment.subject == participant.id);
                let compliant = participant.read_only
                    && assessment.is_some_and(|assessment| {
                        assessment.level == TrustLevel::Trusted
                            && assessment.authority == "AOS Kernel"
                    });
                GovernanceFinding {
                    subject: participant.id.clone(),
                    compliant,
                    evidence: assessment
                        .map(|assessment| assessment.evidence.clone())
                        .unwrap_or_default(),
                    authority: "AOS Kernel".into(),
                }
            })
            .collect::<BTreeSet<_>>();
        EcosystemGovernanceReport {
            compliant: trust.accepted && findings.iter().all(|finding| finding.compliant),
            findings,
        }
    }
}
