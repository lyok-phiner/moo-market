use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_collaboration::CollaborationServices,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct CollaborationExtension;
impl PlatformExtension for CollaborationExtension {
    fn id(&self) -> &'static str {
        "extension.collaboration"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Metrics]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.metrics().health_score.to_string()
    }
}

fn collaboration() -> CollaborationServices<'static> {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(CollaborationExtension));
    let registry = Box::leak(Box::new(registry));
    let ecosystem = EcosystemServices::new(registry);
    let guide = DistributionPlanner::discover(&ecosystem.catalog(), &ecosystem);
    let architecture = Box::leak(Box::new(EcosystemBuilder::build(&guide)));
    CollaborationServices::new(architecture, sdk)
}

#[test]
fn collaboration_coordinates_all_participants_with_evidence() {
    let service = collaboration();
    let result = service.coordinate();
    assert!(result.compatible);
    assert_eq!(result.exchanges.len(), 3);
    assert!(result
        .exchanges
        .iter()
        .all(|exchange| !exchange.references.is_empty()));
}

#[test]
fn collaboration_contract_lookup_is_deterministic() {
    let service = collaboration();
    assert_eq!(service.contracts(), service.contracts());
    assert_eq!(service.contracts().len(), 3);
}
