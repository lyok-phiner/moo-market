use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_collaboration::CollaborationServices,
    akg_compliance::ComplianceAutomation,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_federation::FederationServices,
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    akg_trust::TrustFramework,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct ComplianceExtension;
impl PlatformExtension for ComplianceExtension {
    fn id(&self) -> &'static str {
        "extension.compliance"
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

fn compliance() -> crate::support::akg_compliance::AutomatedComplianceReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(ComplianceExtension));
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
    ComplianceAutomation::evaluate(architecture, &federation, &trust)
}

#[test]
fn automated_compliance_is_complete_and_evidence_backed() {
    let report = compliance();
    assert!(report.compliant);
    assert_eq!(report.checks.len(), 3);
    assert!(report.checks.iter().all(|check| check.passed
        && !check.evidence.is_empty()
        && check.authority == "AOS Kernel"));
}

#[test]
fn automated_compliance_is_deterministic() {
    assert_eq!(compliance(), compliance());
}
