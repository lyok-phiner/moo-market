use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_collaboration::CollaborationServices,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_federation::FederationServices,
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct FederationExtension;
impl PlatformExtension for FederationExtension {
    fn id(&self) -> &'static str {
        "extension.federation"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Metrics]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.metrics().health_score.to_string()
    }
}

fn federation() -> crate::support::akg_federation::FederationResult {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(FederationExtension));
    let registry = Box::leak(Box::new(registry));
    let ecosystem = EcosystemServices::new(registry);
    let guide = DistributionPlanner::discover(&ecosystem.catalog(), &ecosystem);
    let architecture = Box::leak(Box::new(EcosystemBuilder::build(&guide)));
    let collaboration = CollaborationServices::new(architecture, sdk).coordinate();
    FederationServices::federate(
        &[
            ("ecosystem.primary", architecture),
            ("ecosystem.secondary", architecture),
        ],
        &collaboration,
    )
}

#[test]
fn federation_is_deterministic_and_evidence_backed() {
    let first = federation();
    assert_eq!(first, federation());
    assert!(first.compatible);
    assert_eq!(first.contracts.len(), 2);
    assert!(first
        .contracts
        .iter()
        .all(|contract| !contract.shared_evidence.is_empty()));
}

#[test]
fn federation_preserves_authority_boundaries() {
    let result = federation();
    assert!(result
        .contracts
        .iter()
        .all(|contract| contract.authority == "AOS Kernel" && contract.read_only));
}
