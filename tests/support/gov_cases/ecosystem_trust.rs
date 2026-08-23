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
    akg_trust::{TrustFramework, TrustLevel},
    aos_kernel::{load_aos_kernel, repo_root},
};

struct TrustExtension;
impl PlatformExtension for TrustExtension {
    fn id(&self) -> &'static str {
        "extension.trust"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Metrics]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.metrics().health_score.to_string()
    }
}

fn trust() -> crate::support::akg_trust::TrustReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(TrustExtension));
    let registry = Box::leak(Box::new(registry));
    let ecosystem = EcosystemServices::new(registry);
    let guide = DistributionPlanner::discover(&ecosystem.catalog(), &ecosystem);
    let architecture = Box::leak(Box::new(EcosystemBuilder::build(&guide)));
    let collaboration = CollaborationServices::new(architecture, sdk).coordinate();
    let federation = FederationServices::federate(
        &[
            ("ecosystem.primary", architecture),
            ("ecosystem.secondary", architecture),
        ],
        &collaboration,
    );
    TrustFramework::evaluate(architecture, &federation)
}

#[test]
fn trust_evaluation_is_deterministic_and_accepted() {
    let first = trust();
    assert_eq!(first, trust());
    assert!(first.accepted);
    assert_eq!(first.assessments.len(), 3);
    assert!(first.assessments.iter().all(
        |assessment| assessment.level == TrustLevel::Trusted && !assessment.evidence.is_empty()
    ));
}

#[test]
fn trust_assessments_preserve_authority() {
    assert!(trust()
        .assessments
        .iter()
        .all(|assessment| assessment.authority == "AOS Kernel"));
}
