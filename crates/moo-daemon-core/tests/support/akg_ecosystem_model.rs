use std::collections::BTreeSet;

use super::{akg_distribution::AdoptionGuide, akg_extensions::ExtensionCapability};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EcosystemParticipant {
    pub id: String,
    pub role: String,
    pub capabilities: BTreeSet<ExtensionCapability>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CollaborationContract {
    pub participant: String,
    pub shared_capabilities: BTreeSet<ExtensionCapability>,
    pub evidence_required: bool,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcosystemArchitecture {
    pub participants: BTreeSet<EcosystemParticipant>,
    pub contracts: BTreeSet<CollaborationContract>,
}

pub struct EcosystemBuilder;

impl EcosystemBuilder {
    pub fn build(guide: &AdoptionGuide) -> EcosystemArchitecture {
        let capabilities: BTreeSet<ExtensionCapability> = guide
            .profiles
            .iter()
            .flat_map(|profile| {
                profile
                    .capabilities
                    .iter()
                    .filter_map(|name| parse_capability(name))
            })
            .collect();
        let participants: BTreeSet<EcosystemParticipant> = guide
            .profiles
            .iter()
            .map(|profile| EcosystemParticipant {
                id: profile.name.clone(),
                role: format!("{:?}", profile.profile),
                capabilities: capabilities.clone(),
                read_only: profile.read_only,
            })
            .collect();
        let contracts: BTreeSet<CollaborationContract> = participants
            .iter()
            .map(|participant| CollaborationContract {
                participant: participant.id.clone(),
                shared_capabilities: participant.capabilities.clone(),
                evidence_required: true,
                authority: guide.authority.clone(),
            })
            .collect();
        EcosystemArchitecture {
            participants,
            contracts,
        }
    }
}

fn parse_capability(name: &str) -> Option<ExtensionCapability> {
    match name {
        "Metrics" => Some(ExtensionCapability::Metrics),
        "Trends" => Some(ExtensionCapability::Trends),
        "Governance" => Some(ExtensionCapability::Governance),
        "Reporting" => Some(ExtensionCapability::Reporting),
        "Publishing" => Some(ExtensionCapability::Publishing),
        "Continuous" => Some(ExtensionCapability::Continuous),
        _ => None,
    }
}
