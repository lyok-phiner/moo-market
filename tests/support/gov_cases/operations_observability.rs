use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_collaboration::CollaborationServices,
    akg_compliance::ComplianceAutomation,
    akg_coordination::OperationalCoordination,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_governance::EcosystemGovernanceServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_execution::ExecutionAssurance,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_federation::FederationServices,
    akg_gateway::PlatformApiGateway,
    akg_observability::OperationalObservability,
    akg_operations::OperationsServices,
    akg_scheduling::OperationalScheduling,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    akg_trust::TrustFramework,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct ObservabilityExtension;
impl PlatformExtension for ObservabilityExtension {
    fn id(&self) -> &'static str {
        "extension.observability"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Continuous]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.continuous().refreshes.len().to_string()
    }
}

fn observability() -> crate::support::akg_observability::ObservabilityReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(ObservabilityExtension));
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
    let coordination = OperationalCoordination::coordinate(&operations);
    let schedule = OperationalScheduling::schedule(&coordination);
    let assurance = ExecutionAssurance::verify(&schedule);
    OperationalObservability::observe(&schedule, &assurance)
}

#[test]
fn observability_is_healthy_and_evidence_backed() {
    let report = observability();
    assert!(report.healthy);
    assert_eq!(report.observations.len(), 2);
    assert!(report.observations.iter().all(
        |observation| !observation.evidence.is_empty() && observation.authority == "AOS Kernel"
    ));
    assert!(!report.summary.is_empty());
}

#[test]
fn observability_is_deterministic_and_read_only() {
    assert_eq!(observability(), observability());
}
