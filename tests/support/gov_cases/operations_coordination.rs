use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_collaboration::CollaborationServices,
    akg_compliance::ComplianceAutomation,
    akg_coordination::OperationalCoordination,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_governance::EcosystemGovernanceServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_federation::FederationServices,
    akg_gateway::PlatformApiGateway,
    akg_operations::OperationsServices,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    akg_trust::TrustFramework,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct CoordinationExtension;
impl PlatformExtension for CoordinationExtension {
    fn id(&self) -> &'static str {
        "extension.coordination"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Continuous]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.continuous().refreshes.len().to_string()
    }
}

fn coordination() -> crate::support::akg_coordination::CoordinationReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(CoordinationExtension));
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
    let governance = EcosystemGovernanceServices::evaluate(architecture, &trust);
    let compliance = ComplianceAutomation::evaluate(architecture, &federation, &trust);
    let operations = OperationsServices::orchestrate(
        architecture,
        &collaboration,
        &federation,
        &trust,
        &governance,
        &compliance,
    );
    OperationalCoordination::coordinate(&operations)
}

#[test]
fn operational_coordination_synchronizes_evidence_backed_workflows() {
    let report = coordination();
    assert!(report.synchronized);
    assert!(!report.steps.is_empty());
    assert!(report
        .steps
        .windows(2)
        .all(|steps| steps[0].order < steps[1].order));
    assert!(report
        .steps
        .iter()
        .all(|step| step.read_only && !step.evidence.is_empty()));
}

#[test]
fn operational_coordination_is_deterministic() {
    assert_eq!(coordination(), coordination());
}
