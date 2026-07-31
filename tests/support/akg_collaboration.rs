use std::collections::{BTreeMap, BTreeSet};

use super::{
    akg_ecosystem_model::{CollaborationContract, EcosystemArchitecture},
    akg_sdk::SdkClient,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EvidenceExchange {
    pub participant: String,
    pub references: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollaborationResult {
    pub exchanges: BTreeSet<EvidenceExchange>,
    pub compatible: bool,
}

pub struct CollaborationServices<'a> {
    architecture: &'a EcosystemArchitecture,
    sdk: &'a SdkClient<'a>,
}

impl<'a> CollaborationServices<'a> {
    pub fn new(architecture: &'a EcosystemArchitecture, sdk: &'a SdkClient<'a>) -> Self {
        Self { architecture, sdk }
    }
    pub fn coordinate(&self) -> CollaborationResult {
        let references = self
            .sdk
            .metrics()
            .metrics
            .iter()
            .flat_map(|metric| metric.evidence.iter().cloned())
            .collect::<BTreeSet<_>>();
        let exchanges: BTreeSet<EvidenceExchange> = self
            .architecture
            .contracts
            .iter()
            .map(|contract| EvidenceExchange {
                participant: contract.participant.clone(),
                references: references.clone(),
            })
            .collect();
        CollaborationResult {
            compatible: exchanges
                .iter()
                .all(|exchange| !exchange.references.is_empty()),
            exchanges,
        }
    }
    pub fn contracts(&self) -> BTreeMap<String, CollaborationContract> {
        self.architecture
            .contracts
            .iter()
            .map(|contract| (contract.participant.clone(), contract.clone()))
            .collect()
    }
}
