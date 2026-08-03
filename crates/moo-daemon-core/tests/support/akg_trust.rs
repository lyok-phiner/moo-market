use std::collections::BTreeSet;

use super::{akg_ecosystem_model::EcosystemArchitecture, akg_federation::FederationResult};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrustLevel {
    Trusted,
    Review,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TrustAssessment {
    pub subject: String,
    pub level: TrustLevel,
    pub authority: String,
    pub evidence: BTreeSet<String>,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustReport {
    pub assessments: BTreeSet<TrustAssessment>,
    pub accepted: bool,
}

pub struct TrustFramework;

impl TrustFramework {
    pub fn evaluate(
        architecture: &EcosystemArchitecture,
        federation: &FederationResult,
    ) -> TrustReport {
        let mut assessments = BTreeSet::new();
        for participant in &architecture.participants {
            let contract = architecture
                .contracts
                .iter()
                .find(|contract| contract.participant == participant.id);
            let evidence = federation
                .contracts
                .iter()
                .find(|contract| contract.ecosystem.contains("ecosystem"))
                .map(|contract| contract.shared_evidence.clone())
                .unwrap_or_default();
            let trusted = participant.read_only
                && contract.is_some_and(|contract| {
                    contract.evidence_required && contract.authority == "AOS Kernel"
                })
                && !evidence.is_empty();
            assessments.insert(TrustAssessment {
                subject: participant.id.clone(),
                level: if trusted {
                    TrustLevel::Trusted
                } else {
                    TrustLevel::Rejected
                },
                authority: "AOS Kernel".into(),
                evidence,
                issues: if trusted {
                    Vec::new()
                } else {
                    vec!["participant contract or evidence provenance is incomplete".into()]
                },
            });
        }
        TrustReport {
            accepted: federation.compatible
                && assessments
                    .iter()
                    .all(|assessment| assessment.level == TrustLevel::Trusted),
            assessments,
        }
    }
}
