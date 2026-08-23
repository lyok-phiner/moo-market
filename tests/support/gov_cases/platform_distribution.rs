use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_distribution::{DeploymentProfile, DistributionPlanner},
    akg_ecosystem::EcosystemServices,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct DistributionExtension;
impl PlatformExtension for DistributionExtension {
    fn id(&self) -> &'static str {
        "extension.distribution"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Metrics]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.metrics().health_score.to_string()
    }
}

fn guide() -> crate::support::akg_distribution::AdoptionGuide {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(DistributionExtension));
    let registry = Box::leak(Box::new(registry));
    let ecosystem = EcosystemServices::new(registry);
    DistributionPlanner::discover(&ecosystem.catalog(), &ecosystem)
}

#[test]
fn distribution_profiles_are_complete_and_deterministic() {
    let first = guide();
    assert_eq!(first, guide());
    assert_eq!(first.profiles.len(), 3);
    assert!(first
        .profiles
        .iter()
        .any(|profile| profile.profile == DeploymentProfile::Executive));
    assert!(first
        .profiles
        .iter()
        .any(|profile| profile.profile == DeploymentProfile::Engineering));
    assert!(first
        .profiles
        .iter()
        .any(|profile| profile.profile == DeploymentProfile::Continuous));
}

#[test]
fn distribution_preserves_read_only_authority_and_evidence_requirements() {
    let guide = guide();
    assert_eq!(guide.authority, "AOS Kernel");
    assert!(guide
        .profiles
        .iter()
        .all(|profile| profile.read_only && profile.evidence_required));
    assert!(!guide.prerequisites.is_empty());
}
