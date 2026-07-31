use super::{
    akg::ArchitectureKnowledgeGraph,
    akg_autonomous::{AutonomousGovernance, AutonomousGovernanceResult},
    akg_continuous::{ContinuousIntelligence, ContinuousIntelligenceState},
    akg_dashboard::{ArchitectureDashboard, DashboardBuilder},
    akg_metrics::{MetricsFramework, MetricsSnapshot},
    akg_publishing::{PublicationBundle, PublishingEngine},
    akg_reporting::{IntelligenceReports, ReportingEngine},
    akg_trends::{TrendAnalyzer, TrendReport},
    aos_kernel::AosKernel,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformSnapshot {
    pub metrics: MetricsSnapshot,
    pub trends: TrendReport,
    pub autonomous: AutonomousGovernanceResult,
    pub dashboard: ArchitectureDashboard,
    pub reports: IntelligenceReports,
    pub publications: PublicationBundle,
    pub continuous: ContinuousIntelligenceState,
}

pub struct ArchitectureIntelligencePlatform;

impl ArchitectureIntelligencePlatform {
    pub fn build(kernel: &AosKernel, graph: &ArchitectureKnowledgeGraph) -> PlatformSnapshot {
        let metrics = MetricsFramework::new(kernel, graph).snapshot();
        let trends = TrendAnalyzer::compare(&metrics, &metrics);
        let autonomous = AutonomousGovernance::new(kernel, graph).evaluate();
        let dashboard = DashboardBuilder::build(
            &metrics,
            &trends,
            autonomous.compliance.clone(),
            &autonomous.actions,
            &autonomous.evolution_plan,
        );
        let reports = ReportingEngine::generate(&dashboard, &metrics, &trends);
        let publications = PublishingEngine::publish(&reports);
        let continuous = ContinuousIntelligence::run(kernel, graph, 2);
        PlatformSnapshot {
            metrics,
            trends,
            autonomous,
            dashboard,
            reports,
            publications,
            continuous,
        }
    }
}
