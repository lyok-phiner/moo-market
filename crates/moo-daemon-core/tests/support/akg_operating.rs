use std::collections::BTreeSet;

use super::{
    akg::ArchitectureKnowledgeGraph,
    akg_autonomous::{AutonomousGovernance, ComplianceState, GovernanceAction},
    akg_planning::EvolutionPlan,
    aos_kernel::AosKernel,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum HealthBand {
    Healthy,
    Watch,
    AtRisk,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArchitectureMetric {
    pub id: String,
    pub value: u64,
    pub band: HealthBand,
    pub evidence: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatingIntelligenceReport {
    pub metrics: BTreeSet<ArchitectureMetric>,
    pub compliance: ComplianceState,
    pub actions: BTreeSet<GovernanceAction>,
    pub evolution_plan: EvolutionPlan,
    pub executive_summary: String,
}

pub struct ArchitectureOperatingIntelligence<'a> {
    kernel: &'a AosKernel,
    graph: &'a ArchitectureKnowledgeGraph,
}

impl<'a> ArchitectureOperatingIntelligence<'a> {
    pub fn new(kernel: &'a AosKernel, graph: &'a ArchitectureKnowledgeGraph) -> Self {
        Self { kernel, graph }
    }

    pub fn report(&self) -> OperatingIntelligenceReport {
        let result = AutonomousGovernance::new(self.kernel, self.graph).evaluate();
        let node_count = self.graph.nodes.len() as u64;
        let edge_count = self.graph.edges.len() as u64;
        let accepted_plugins = self
            .kernel
            .plugins
            .iter()
            .filter(|p| p.status == "accepted")
            .count() as u64;
        let active_baselines = self
            .kernel
            .baselines
            .iter()
            .filter(|b| b.status == "active")
            .count() as u64;
        let mut metrics = BTreeSet::new();
        metrics.insert(metric(
            "aoi.graph.nodes",
            node_count,
            HealthBand::Healthy,
            ["akg.nodes"],
        ));
        metrics.insert(metric(
            "aoi.graph.edges",
            edge_count,
            HealthBand::Healthy,
            ["akg.edges"],
        ));
        metrics.insert(metric(
            "aoi.accepted.plugins",
            accepted_plugins,
            if accepted_plugins > 0 {
                HealthBand::Healthy
            } else {
                HealthBand::Watch
            },
            ["aos.plugins"],
        ));
        metrics.insert(metric(
            "aoi.active.baselines",
            active_baselines,
            if active_baselines > 0 {
                HealthBand::Healthy
            } else {
                HealthBand::AtRisk
            },
            ["aos.baselines"],
        ));
        let executive_summary = match result.compliance {
            ComplianceState::Compliant => "Architecture operating intelligence reports a compliant, traceable governance state.".into(),
            ComplianceState::ReviewRequired => "Architecture operating intelligence reports a state requiring governance review.".into(),
            ComplianceState::NonCompliant => "Architecture operating intelligence reports a non-compliant governance state requiring action.".into(),
        };
        OperatingIntelligenceReport {
            metrics,
            compliance: result.compliance,
            actions: result.actions,
            evolution_plan: result.evolution_plan,
            executive_summary,
        }
    }
}

fn metric<const N: usize>(
    id: &str,
    value: u64,
    band: HealthBand,
    evidence: [&str; N],
) -> ArchitectureMetric {
    ArchitectureMetric {
        id: id.into(),
        value,
        band,
        evidence: evidence.into_iter().map(str::to_owned).collect(),
    }
}
