mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_platform::ArchitectureIntelligencePlatform,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn platform() -> support::akg_platform::PlatformSnapshot {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    ArchitectureIntelligencePlatform::build(kernel, graph)
}

#[test]
fn platform_integrates_all_aoi_capabilities() {
    let platform = platform();
    assert!(!platform.metrics.metrics.is_empty());
    assert!(!platform.trends.metrics.is_empty());
    assert!(platform.autonomous.evolution_plan.governance_consistent);
    assert!(!platform.dashboard.kpis.is_empty());
    assert!(!platform.reports.executive.summary.is_empty());
    assert_eq!(platform.publications.artifacts.len(), 2);
    assert_eq!(platform.continuous.refreshes.len(), 2);
}

#[test]
fn platform_snapshot_is_deterministic_and_evidence_backed() {
    let first = platform();
    assert_eq!(first, platform());
    assert!(first
        .metrics
        .metrics
        .iter()
        .all(|metric| !metric.evidence.is_empty()));
    assert!(first
        .dashboard
        .kpis
        .iter()
        .all(|kpi| !kpi.evidence.is_empty()));
    assert!(first
        .publications
        .artifacts
        .iter()
        .all(|artifact| artifact.evidence_count > 0));
}
