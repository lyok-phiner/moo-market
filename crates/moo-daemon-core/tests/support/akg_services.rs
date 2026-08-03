use super::{
    akg::ArchitectureKnowledgeGraph,
    akg_platform::{ArchitectureIntelligencePlatform, PlatformSnapshot},
    aos_kernel::AosKernel,
};

pub trait MetricsService {
    fn metrics(&self) -> &super::akg_metrics::MetricsSnapshot;
}
pub trait TrendService {
    fn trends(&self) -> &super::akg_trends::TrendReport;
}
pub trait GovernanceService {
    fn governance(&self) -> &super::akg_autonomous::AutonomousGovernanceResult;
}
pub trait ReportingService {
    fn reports(&self) -> &super::akg_reporting::IntelligenceReports;
}
pub trait PublishingService {
    fn publications(&self) -> &super::akg_publishing::PublicationBundle;
}
pub trait ContinuousService {
    fn continuous(&self) -> &super::akg_continuous::ContinuousIntelligenceState;
}

pub struct PlatformServices<'a> {
    snapshot: PlatformSnapshot,
    _kernel: &'a AosKernel,
    _graph: &'a ArchitectureKnowledgeGraph,
}

impl<'a> PlatformServices<'a> {
    pub fn build(kernel: &'a AosKernel, graph: &'a ArchitectureKnowledgeGraph) -> Self {
        Self {
            snapshot: ArchitectureIntelligencePlatform::build(kernel, graph),
            _kernel: kernel,
            _graph: graph,
        }
    }
    pub fn snapshot(&self) -> &PlatformSnapshot {
        &self.snapshot
    }
}

impl MetricsService for PlatformServices<'_> {
    fn metrics(&self) -> &super::akg_metrics::MetricsSnapshot {
        &self.snapshot.metrics
    }
}
impl TrendService for PlatformServices<'_> {
    fn trends(&self) -> &super::akg_trends::TrendReport {
        &self.snapshot.trends
    }
}
impl GovernanceService for PlatformServices<'_> {
    fn governance(&self) -> &super::akg_autonomous::AutonomousGovernanceResult {
        &self.snapshot.autonomous
    }
}
impl ReportingService for PlatformServices<'_> {
    fn reports(&self) -> &super::akg_reporting::IntelligenceReports {
        &self.snapshot.reports
    }
}
impl PublishingService for PlatformServices<'_> {
    fn publications(&self) -> &super::akg_publishing::PublicationBundle {
        &self.snapshot.publications
    }
}
impl ContinuousService for PlatformServices<'_> {
    fn continuous(&self) -> &super::akg_continuous::ContinuousIntelligenceState {
        &self.snapshot.continuous
    }
}
