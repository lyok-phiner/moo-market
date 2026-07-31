mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_metrics::{MetricBand, MetricsFramework},
    aos_kernel::{load_aos_kernel, repo_root},
};

fn snapshot() -> support::akg_metrics::MetricsSnapshot {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    MetricsFramework::new(kernel, graph).snapshot()
}

#[test]
fn canonical_metrics_are_complete_and_traceable() {
    let snapshot = snapshot();
    for metric in &snapshot.metrics {
        assert!(!metric.id.is_empty());
        assert!(!metric.unit.is_empty());
        assert!(!metric.evidence.is_empty());
        assert!(metric.score <= 100);
    }
    assert!(snapshot
        .metrics
        .iter()
        .any(|m| m.id == "aoi.kpi.accepted_plugins"));
    assert!(snapshot
        .metrics
        .iter()
        .any(|m| m.id == "aoi.kpi.active_baselines"));
}

#[test]
fn health_score_is_deterministic_and_bounded() {
    let first = snapshot();
    assert_eq!(first, snapshot());
    assert!(first.health_score <= 100);
    assert!(!first.evidence_revision.is_empty());
}

#[test]
fn metric_bands_are_ordered() {
    assert!(MetricBand::Healthy < MetricBand::Watch);
    assert!(MetricBand::Watch < MetricBand::AtRisk);
    assert!(MetricBand::AtRisk < MetricBand::Critical);
}
