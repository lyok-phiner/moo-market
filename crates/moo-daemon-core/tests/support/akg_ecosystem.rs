use std::collections::BTreeMap;

use super::{
    akg_extensions::{ExtensionCapability, ExtensionRegistry},
    akg_sdk::SdkClient,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CapabilityMetadata {
    pub capability: ExtensionCapability,
    pub endpoint: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcosystemCatalog {
    pub extensions: Vec<&'static str>,
    pub capabilities: BTreeMap<ExtensionCapability, CapabilityMetadata>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityResult {
    pub compatible: bool,
    pub issues: Vec<String>,
}

pub struct EcosystemServices<'a> {
    registry: &'a ExtensionRegistry<'a>,
}

impl<'a> EcosystemServices<'a> {
    pub fn new(registry: &'a ExtensionRegistry<'a>) -> Self {
        Self { registry }
    }
    pub fn discover(&self) -> Vec<&'static str> {
        self.registry.ids()
    }
    pub fn catalog(&self) -> EcosystemCatalog {
        let mut capabilities = BTreeMap::new();
        for capability in [
            ExtensionCapability::Metrics,
            ExtensionCapability::Trends,
            ExtensionCapability::Governance,
            ExtensionCapability::Reporting,
            ExtensionCapability::Publishing,
            ExtensionCapability::Continuous,
        ] {
            let endpoint = format!("{:?}", ExtensionRegistry::endpoint_capability(capability));
            capabilities.insert(
                capability,
                CapabilityMetadata {
                    capability,
                    endpoint,
                    read_only: true,
                },
            );
        }
        EcosystemCatalog {
            extensions: self.registry.ids(),
            capabilities,
        }
    }
    pub fn validate_compatibility(&self, sdk: &SdkClient<'a>) -> CompatibilityResult {
        let mut issues = Vec::new();
        if sdk.metrics().metrics.is_empty() {
            issues.push("metrics endpoint returned no metrics".into());
        }
        if sdk.continuous().refreshes.is_empty() {
            issues.push("continuous endpoint returned no refreshes".into());
        }
        CompatibilityResult {
            compatible: issues.is_empty(),
            issues,
        }
    }
}
