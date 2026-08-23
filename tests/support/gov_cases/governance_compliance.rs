use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_collaboration::CollaborationServices,
    akg_compliance::ComplianceAutomation,
    akg_coordination::OperationalCoordination,
    akg_distribution::DistributionPlanner,
    akg_ecosystem::EcosystemServices,
    akg_ecosystem_governance::EcosystemGovernanceServices,
    akg_ecosystem_model::EcosystemBuilder,
    akg_excellence::OperationalExcellence,
    akg_execution::ExecutionAssurance,
    akg_extensions::{ExtensionRegistry, PlatformExtension},
    akg_federation::FederationServices,
    akg_gateway::PlatformApiGateway,
    akg_governance_compliance::GovernanceCompliance,
    akg_governance_policy::GovernancePolicyServices,
    akg_intelligence_governance::ArchitectureIntelligenceGovernance,
    akg_lifecycle::ArchitectureLifecycle,
    akg_lifecycle_assurance::LifecycleAssurance,
    akg_lifecycle_coordination::LifecycleCoordination,
    akg_lifecycle_observability::LifecycleObservability,
    akg_lifecycle_optimization::LifecycleOptimization,
    akg_lifecycle_planning::LifecyclePlanning,
    akg_lifecycle_scheduling::LifecycleScheduling,
    akg_observability::OperationalObservability,
    akg_operations::OperationsServices,
    akg_optimization::OperationalOptimization,
    akg_scheduling::OperationalScheduling,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    akg_trust::TrustFramework,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct ComplianceExtension;
impl PlatformExtension for ComplianceExtension {
    fn id(&self) -> &'static str {
        "extension.governance-compliance"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Continuous]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.continuous().refreshes.len().to_string()
    }
}

fn compliance() -> crate::support::akg_governance_compliance::GovernanceComplianceReport {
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
    let governance_services = EcosystemGovernanceServices::evaluate(architecture, &trust);
    let compliance_services = ComplianceAutomation::evaluate(architecture, &federation, &trust);
    let operations = OperationsServices::orchestrate(
        architecture,
        &collaboration,
        &federation,
        &trust,
        &governance_services,
        &compliance_services,
    );
    let operational_coordination = OperationalCoordination::coordinate(&operations);
    let schedule = OperationalScheduling::schedule(&operational_coordination);
    let operational_assurance = ExecutionAssurance::verify(&schedule);
    let operational_observability =
        OperationalObservability::observe(&schedule, &operational_assurance);
    let operational_optimization =
        OperationalOptimization::analyze(&operational_observability, &operational_assurance);
    let excellence = OperationalExcellence::evaluate(
        &schedule,
        &operational_coordination,
        &operational_assurance,
        &operational_observability,
        &operational_optimization,
    );
    let lifecycle = ArchitectureLifecycle::evaluate(
        &operational_coordination,
        &schedule,
        &operational_assurance,
        &operational_observability,
        &operational_optimization,
        &excellence,
    );
    let planning = LifecyclePlanning::plan(&lifecycle);
    let coordination = LifecycleCoordination::coordinate(&planning);
    let scheduling = LifecycleScheduling::schedule(&coordination);
    let assurance = LifecycleAssurance::verify(&scheduling);
    let observability = LifecycleObservability::observe(&assurance);
    let optimization = LifecycleOptimization::analyze(&observability);
    let governance = ArchitectureIntelligenceGovernance::evaluate(&lifecycle, &optimization);
    let policy = GovernancePolicyServices::evaluate(&governance);
    GovernanceCompliance::validate(&policy)
}

#[test]
fn governance_compliance_is_verified_and_evidence_backed() {
    let report = compliance();
    assert!(report.compliant);
    assert!(report.deterministic);
    assert!(report.read_only);
    assert!(report.evidence_continuous);
    assert_eq!(report.checks.len(), 4);
    assert!(report.checks.iter().all(|check| check.compliant
        && !check.evidence.is_empty()
        && check.authority == "AOS Kernel"));
}

#[test]
fn governance_compliance_is_deterministic_and_read_only() {
    assert_eq!(compliance(), compliance());
}
