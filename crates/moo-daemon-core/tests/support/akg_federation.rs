use std::collections::BTreeSet;

use super::{akg_collaboration::CollaborationResult, akg_ecosystem_model::EcosystemArchitecture};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FederationContract {
    pub ecosystem: String,
    pub shared_evidence: BTreeSet<String>,
    pub authority: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FederationResult {
    pub contracts: BTreeSet<FederationContract>,
    pub compatible: bool,
}

pub struct FederationServices;

impl FederationServices {
    pub fn federate(
        architectures: &[(&str, &EcosystemArchitecture)],
        collaboration: &CollaborationResult,
    ) -> FederationResult {
        let evidence = collaboration
            .exchanges
            .iter()
            .flat_map(|exchange| exchange.references.iter().cloned())
            .collect::<BTreeSet<_>>();
        let contracts = architectures
            .iter()
            .map(|(name, _)| FederationContract {
                ecosystem: (*name).into(),
                shared_evidence: evidence.clone(),
                authority: "AOS Kernel".into(),
                read_only: true,
            })
            .collect::<BTreeSet<_>>();
        FederationResult {
            compatible: collaboration.compatible
                && contracts
                    .iter()
                    .all(|contract| contract.read_only && !contract.shared_evidence.is_empty()),
            contracts,
        }
    }
}
