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
    akg_governance_excellence::GovernanceExcellence,
    akg_governance_lifecycle::GovernanceLifecycleIntegration,
    akg_governance_observability::GovernanceObservability,
    akg_governance_optimization::GovernanceOptimization,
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
    akg_platform::ArchitectureIntelligencePlatform,
    akg_platform_assurance::PlatformAssurance,
    akg_platform_coordination::PlatformCoordination,
    akg_platform_excellence::PlatformExcellence,
    akg_platform_integration::ArchitectureIntelligencePlatformIntegration,
    akg_platform_lifecycle::PlatformLifecycleIntegration,
    akg_platform_orchestration::PlatformOrchestration,
    akg_platform_services_integration::PlatformIntegrationServices,
    akg_scheduling::OperationalScheduling,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    akg_trust::TrustFramework,
    akg_unified_assurance::UnifiedServiceAssurance,
    akg_unified_catalog::UnifiedServiceCatalog,
    akg_unified_discovery::UnifiedServiceDiscovery,
    akg_unified_excellence::UnifiedServiceExcellence,
    akg_unified_orchestration::UnifiedServiceOrchestration,
    akg_unified_registry::UnifiedServiceRegistry,
    akg_unified_services::ArchitectureIntelligenceUnifiedServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

struct ExcellenceExtension;
impl PlatformExtension for ExcellenceExtension {
    fn id(&self) -> &'static str {
        "extension.unified-excellence"
    }
    fn capabilities(&self) -> &'static [crate::support::akg_extensions::ExtensionCapability] {
        &[crate::support::akg_extensions::ExtensionCapability::Continuous]
    }
    fn evaluate(&self, sdk: &SdkClient<'_>) -> String {
        sdk.continuous().refreshes.len().to_string()
    }
}

fn outcomes() -> (
    crate::support::akg_unified_orchestration::UnifiedOrchestrationReport,
    crate::support::akg_unified_assurance::UnifiedAssuranceReport,
) {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let platform_services = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(platform_services)));
    let sdk = Box::leak(Box::new(SdkClient::new(gateway)));
    let mut registry = ExtensionRegistry::new(sdk);
    registry.register(Box::new(ExcellenceExtension));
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
    let operational_excellence = OperationalExcellence::evaluate(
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
        &operational_excellence,
    );
    let planning = LifecyclePlanning::plan(&lifecycle);
    let lifecycle_coordination = LifecycleCoordination::coordinate(&planning);
    let lifecycle_scheduling = LifecycleScheduling::schedule(&lifecycle_coordination);
    let lifecycle_assurance = LifecycleAssurance::verify(&lifecycle_scheduling);
    let lifecycle_observability = LifecycleObservability::observe(&lifecycle_assurance);
    let lifecycle_optimization = LifecycleOptimization::analyze(&lifecycle_observability);
    let intelligence =
        ArchitectureIntelligenceGovernance::evaluate(&lifecycle, &lifecycle_optimization);
    let policy = GovernancePolicyServices::evaluate(&intelligence);
    let governance_compliance = GovernanceCompliance::validate(&policy);
    let governance_observability = GovernanceObservability::observe(&governance_compliance);
    let governance_optimization = GovernanceOptimization::analyze(&governance_observability);
    let governance_excellence = GovernanceExcellence::evaluate(
        &policy,
        &governance_compliance,
        &governance_observability,
        &governance_optimization,
    );
    let governance = GovernanceLifecycleIntegration::integrate(
        &lifecycle,
        &policy,
        &governance_compliance,
        &governance_observability,
        &governance_optimization,
        &governance_excellence,
    );
    let platform = ArchitectureIntelligencePlatform::build(kernel, graph);
    let integration =
        ArchitectureIntelligencePlatformIntegration::integrate(&platform, &operations, &governance);
    let services = PlatformIntegrationServices::coordinate(&integration);
    let coordination = PlatformCoordination::coordinate(&services);
    let orchestration = PlatformOrchestration::orchestrate(&coordination);
    let assurance = PlatformAssurance::verify(&orchestration);
    let excellence = PlatformExcellence::evaluate(&integration, &orchestration, &assurance);
    let platform_lifecycle = PlatformLifecycleIntegration::integrate(
        &lifecycle,
        &integration,
        &coordination,
        &orchestration,
        &assurance,
        &excellence,
    );
    let unified = ArchitectureIntelligenceUnifiedServices::unify(&platform_lifecycle);
    let registry = UnifiedServiceRegistry::build(&unified);
    let catalog = UnifiedServiceCatalog::build(&registry);
    let discovery = UnifiedServiceDiscovery::all(&catalog);
    let orchestration = UnifiedServiceOrchestration::orchestrate(&discovery);
    let assurance = UnifiedServiceAssurance::verify(&orchestration);
    (orchestration, assurance)
}

#[test]
fn unified_excellence_is_established_and_evidence_backed() {
    let (orchestration, assurance) = outcomes();
    let report = UnifiedServiceExcellence::evaluate(&orchestration, &assurance);
    assert!(report.excellent);
    assert_eq!(report.score, 100);
    assert!(report.evidence_continuous);
    assert!(report.deterministic);
    assert!(report.read_only);
    assert_eq!(report.dimensions.len(), 2);
    assert!(report
        .dimensions
        .iter()
        .all(|dimension| dimension.score == 100
            && !dimension.evidence.is_empty()
            && dimension.authority == "AOS Kernel"));
}

#[test]
fn unified_excellence_is_deterministic_and_read_only() {
    let (orchestration, assurance) = outcomes();
    assert_eq!(
        UnifiedServiceExcellence::evaluate(&orchestration, &assurance),
        UnifiedServiceExcellence::evaluate(&orchestration, &assurance)
    );
}
