use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct EcosystemExtension;
impl PlatformExtension for EcosystemExtension {
    fn id(&self) -> &'static str {
        "extension.ecosystem"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Metrics]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.metrics().health_score.to_string()
    }
}

fn architecture() -> crate::support::akg_ecosystem_model::EcosystemArchitecture {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(EcosystemExtension));
    let registry = Box::leak(Box::new(registry));
    let ecosystem = EcosystemServices::new(registry);
    let guide = DistributionPlanner::discover(&ecosystem.catalog(), &ecosystem);
    EcosystemBuilder::build(&guide)
}

#[test]
fn ecosystem_architecture_is_deterministic_and_collaborative() {
    let first = architecture();
    assert_eq!(first, architecture());
    assert_eq!(first.participants.len(), 3);
    assert_eq!(first.contracts.len(), 3);
    assert!(first
        .contracts
        .iter()
        .all(|contract| contract.evidence_required && contract.authority == "AOS Kernel"));
}

#[test]
fn ecosystem_participants_are_read_only_and_capable() {
    let architecture = architecture();
    assert!(architecture
        .participants
        .iter()
        .all(|participant| participant.read_only && !participant.capabilities.is_empty()));
}
