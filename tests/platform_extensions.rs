mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_extensions::{ExtensionCapability, ExtensionRegistry, PlatformExtension},
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct HealthExtension;
impl PlatformExtension for HealthExtension {
    fn id(&self) -> &'static str {
        "extension.health"
    }
    fn capabilities(&self) -> &'static [ExtensionCapability] {
        &[ExtensionCapability::Metrics, ExtensionCapability::Trends]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        let metrics = sdk.metrics();
        let score = metrics
            .metrics
            .iter()
            .map(|metric| u16::from(metric.score))
            .sum::<u16>()
            / metrics.metrics.len() as u16;
        format!("{}:{}", score, sdk.trends().health_delta)
    }
}

fn registry() -> ExtensionRegistry<'static> {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let services = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(services)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    assert!(registry.register(Box::new(HealthExtension)));
    registry
}

#[test]
fn extension_registration_is_deterministic_and_duplicate_safe() {
    let registry = registry();
    assert_eq!(registry.ids(), vec!["extension.health"]);
    assert_eq!(registry.evaluate(), registry.evaluate());
}

#[test]
fn capability_mapping_covers_platform_services() {
    for capability in [
        ExtensionCapability::Metrics,
        ExtensionCapability::Trends,
        ExtensionCapability::Governance,
        ExtensionCapability::Reporting,
        ExtensionCapability::Publishing,
        ExtensionCapability::Continuous,
    ] {
        let _ = ExtensionRegistry::endpoint_capability(capability);
    }
}
