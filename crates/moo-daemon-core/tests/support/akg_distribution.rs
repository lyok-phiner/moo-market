use super::akg_ecosystem::{EcosystemCatalog, EcosystemServices};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeploymentProfile {
    Executive,
    Engineering,
    Continuous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistributionPackage {
    pub name: String,
    pub profile: DeploymentProfile,
    pub capabilities: Vec<String>,
    pub read_only: bool,
    pub evidence_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptionGuide {
    pub profiles: Vec<DistributionPackage>,
    pub authority: String,
    pub prerequisites: Vec<String>,
}

pub struct DistributionPlanner;

impl DistributionPlanner {
    pub fn plan(catalog: &EcosystemCatalog) -> AdoptionGuide {
        let capabilities = catalog
            .capabilities
            .keys()
            .map(|capability| format!("{capability:?}"))
            .collect::<Vec<_>>();
        let make = |name: &str, profile: DeploymentProfile| DistributionPackage {
            name: name.into(),
            profile,
            capabilities: capabilities.clone(),
            read_only: true,
            evidence_required: true,
        };
        AdoptionGuide {
            profiles: vec![
                make("aoi-executive", DeploymentProfile::Executive),
                make("aoi-engineering", DeploymentProfile::Engineering),
                make("aoi-continuous", DeploymentProfile::Continuous),
            ],
            authority: "AOS Kernel".into(),
            prerequisites: vec![
                "accepted AOS Kernel".into(),
                "read-only AKG projection".into(),
                "evidence-backed platform services".into(),
            ],
        }
    }

    pub fn discover(catalog: &EcosystemCatalog, services: &EcosystemServices<'_>) -> AdoptionGuide {
        let _ = services.discover();
        Self::plan(catalog)
    }
}
