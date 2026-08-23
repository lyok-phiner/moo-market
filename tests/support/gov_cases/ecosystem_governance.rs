use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_collaboration::CollaborationServices,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_governance::EcosystemGovernanceServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_federation::FederationServices,
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    akg_trust::TrustFramework,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct GovernanceExtension;
impl PlatformExtension for GovernanceExtension {
    fn id(&self) -> &'static str {
        "extension.governance"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Governance]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.governance()
            .evolution_plan
            .governance_consistent
            .to_string()
    }
}

fn governance() -> crate::support::akg_ecosystem_governance::EcosystemGovernanceReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(GovernanceExtension));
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
    let trust = TrustFramework::evaluate(architecture, &federation);
    EcosystemGovernanceServices::evaluate(architecture, &trust)
}

#[test]
fn ecosystem_governance_is_compliant_and_evidence_backed() {
    let report = governance();
    assert!(report.compliant);
    assert_eq!(report.findings.len(), 3);
    assert!(report.findings.iter().all(|finding| finding.compliant
        && !finding.evidence.is_empty()
        && finding.authority == "AOS Kernel"));
}

#[test]
fn ecosystem_governance_evaluation_is_deterministic() {
    assert_eq!(governance(), governance());
}
