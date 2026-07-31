use std::collections::BTreeSet;

use super::{akg::ArchitectureKnowledgeGraph, aos_kernel::AosKernel};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum MetricBand {
    Healthy,
    Watch,
    AtRisk,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CanonicalMetric {
    pub id: String,
    pub value: u64,
    pub unit: String,
    pub band: MetricBand,
    pub score: u8,
    pub evidence: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricsSnapshot {
    pub metrics: BTreeSet<CanonicalMetric>,
    pub health_score: u8,
    pub evidence_revision: String,
}

pub struct MetricsFramework<'a> {
    kernel: &'a AosKernel,
    graph: &'a ArchitectureKnowledgeGraph,
}

impl<'a> MetricsFramework<'a> {
    pub fn new(kernel: &'a AosKernel, graph: &'a ArchitectureKnowledgeGraph) -> Self {
        Self { kernel, graph }
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        let mut metrics = BTreeSet::new();
        let accepted = self
            .kernel
            .plugins
            .iter()
            .filter(|p| p.status == "accepted")
            .count() as u64;
        let baselines = self
            .kernel
            .baselines
            .iter()
            .filter(|b| b.status == "active")
            .count() as u64;
        let graph_nodes = self.graph.nodes.len() as u64;
        let graph_edges = self.graph.edges.len() as u64;
        metrics.insert(metric(
            "aoi.kpi.accepted_plugins",
            accepted,
            "count",
            if accepted > 0 {
                MetricBand::Healthy
            } else {
                MetricBand::Watch
            },
            if accepted > 0 { 100 } else { 50 },
            ["aos.plugins"],
        ));
        metrics.insert(metric(
            "aoi.kpi.active_baselines",
            baselines,
            "count",
            if baselines > 0 {
                MetricBand::Healthy
            } else {
                MetricBand::AtRisk
            },
            if baselines > 0 { 100 } else { 25 },
            ["aos.baselines"],
        ));
        metrics.insert(metric(
            "aoi.kpi.graph_nodes",
            graph_nodes,
            "count",
            MetricBand::Healthy,
            100,
            ["akg.nodes"],
        ));
        metrics.insert(metric(
            "aoi.kpi.graph_edges",
            graph_edges,
            "count",
            MetricBand::Healthy,
            100,
            ["akg.edges"],
        ));
        let health_score = metrics
            .iter()
            .map(|metric| u16::from(metric.score))
            .sum::<u16>()
            / metrics.len() as u16;
        let evidence_revision = self
            .kernel
            .baselines
            .iter()
            .filter(|b| b.status == "active")
            .map(|b| b.repository_revision.clone())
            .max()
            .unwrap_or_default();
        MetricsSnapshot {
            metrics,
            health_score: health_score as u8,
            evidence_revision,
        }
    }
}

fn metric<const N: usize>(
    id: &str,
    value: u64,
    unit: &str,
    band: MetricBand,
    score: u8,
    evidence: [&str; N],
) -> CanonicalMetric {
    CanonicalMetric {
        id: id.into(),
        value,
        unit: unit.into(),
        band,
        score,
        evidence: evidence.into_iter().map(str::to_owned).collect(),
    }
}
