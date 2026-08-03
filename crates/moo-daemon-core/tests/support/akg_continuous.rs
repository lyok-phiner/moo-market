use super::{
    akg::ArchitectureKnowledgeGraph,
    akg_metrics::{MetricsFramework, MetricsSnapshot},
    akg_trends::{TrendAnalyzer, TrendReport},
    aos_kernel::AosKernel,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntelligenceRefresh {
    pub sequence: u64,
    pub snapshot: MetricsSnapshot,
    pub trend: TrendReport,
    pub evidence_revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuousIntelligenceState {
    pub refreshes: Vec<IntelligenceRefresh>,
}

pub struct ContinuousIntelligence;

impl ContinuousIntelligence {
    pub fn refresh(
        kernel: &AosKernel,
        graph: &ArchitectureKnowledgeGraph,
        previous: Option<&MetricsSnapshot>,
        sequence: u64,
    ) -> IntelligenceRefresh {
        let snapshot = MetricsFramework::new(kernel, graph).snapshot();
        let trend = TrendAnalyzer::compare(previous.unwrap_or(&snapshot), &snapshot);
        IntelligenceRefresh {
            sequence,
            evidence_revision: snapshot.evidence_revision.clone(),
            snapshot,
            trend,
        }
    }

    pub fn run(
        kernel: &AosKernel,
        graph: &ArchitectureKnowledgeGraph,
        count: u64,
    ) -> ContinuousIntelligenceState {
        let mut refreshes = Vec::new();
        let mut previous = None;
        for sequence in 0..count {
            let refresh = Self::refresh(kernel, graph, previous.as_ref(), sequence);
            previous = Some(refresh.snapshot.clone());
            refreshes.push(refresh);
        }
        ContinuousIntelligenceState { refreshes }
    }
}
