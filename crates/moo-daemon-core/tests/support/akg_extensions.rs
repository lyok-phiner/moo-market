use std::collections::BTreeMap;

use super::{akg_gateway::GatewayEndpoint, akg_sdk::SdkClient};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExtensionCapability {
    Metrics,
    Trends,
    Governance,
    Reporting,
    Publishing,
    Continuous,
}

pub trait PlatformExtension {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> &'static [ExtensionCapability];
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String;
}

pub struct ExtensionRegistry<'a> {
    sdk: &'a SdkClient<'a>,
    extensions: BTreeMap<&'static str, Box<dyn PlatformExtension>>,
}

impl<'a> ExtensionRegistry<'a> {
    pub fn new(sdk: &'a SdkClient<'a>) -> Self {
        Self {
            sdk,
            extensions: BTreeMap::new(),
        }
    }
    pub fn register(&mut self, extension: Box<dyn PlatformExtension>) -> bool {
        let id = extension.id();
        if self.extensions.contains_key(id) {
            false
        } else {
            self.extensions.insert(id, extension);
            true
        }
    }
    pub fn ids(&self) -> Vec<&'static str> {
        self.extensions.keys().copied().collect()
    }
    pub fn evaluate(&self) -> BTreeMap<&'static str, String> {
        self.extensions
            .iter()
            .map(|(id, extension)| (*id, extension.evaluate(self.sdk)))
            .collect()
    }
    pub fn endpoint_capability(capability: ExtensionCapability) -> GatewayEndpoint {
        match capability {
            ExtensionCapability::Metrics => GatewayEndpoint::Metrics,
            ExtensionCapability::Trends => GatewayEndpoint::Trends,
            ExtensionCapability::Governance => GatewayEndpoint::Governance,
            ExtensionCapability::Reporting => GatewayEndpoint::Reports,
            ExtensionCapability::Publishing => GatewayEndpoint::Publications,
            ExtensionCapability::Continuous => GatewayEndpoint::Continuous,
        }
    }
}
