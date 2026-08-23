use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_ecosystem::EcosystemServices,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct ExampleExtension;
impl PlatformExtension for ExampleExtension {
    fn id(&self) -> &'static str {
        "extension.ecosystem-example"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Metrics]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.metrics().health_score.to_string()
    }
}

fn services() -> (EcosystemServices<'static>, &'static SdkClient<'static>) {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = Box::new(ExtensionRegistry::new(sdk));
    registry.register(Box::new(ExampleExtension));
    let registry = Box::leak(registry);
    (EcosystemServices::new(registry), sdk)
}

#[test]
fn ecosystem_discovery_and_catalog_are_deterministic() {
    let (services, _) = services();
    assert_eq!(services.discover(), vec!["extension.ecosystem-example"]);
    let catalog = services.catalog();
    assert_eq!(catalog.extensions, services.discover());
    assert_eq!(catalog.capabilities.len(), 6);
    assert!(catalog
        .capabilities
        .values()
        .all(|metadata| metadata.read_only));
}

#[test]
fn compatibility_validation_is_read_only_and_traceable() {
    let (services, sdk) = services();
    let result = services.validate_compatibility(sdk);
    assert!(result.compatible);
    assert!(result.issues.is_empty());
}
