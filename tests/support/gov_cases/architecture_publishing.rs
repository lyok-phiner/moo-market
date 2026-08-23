use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_autonomous::AutonomousGovernance,
    akg_dashboard::DashboardBuilder,
    akg_metrics::MetricsFramework,
    akg_publishing::PublishingEngine,
    akg_reporting::ReportingEngine,
    akg_trends::TrendAnalyzer,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn bundle() -> crate::support::akg_publishing::PublicationBundle {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let metrics = MetricsFramework::new(kernel, graph).snapshot();
    let trends = TrendAnalyzer::compare(&metrics, &metrics);
    let autonomous = AutonomousGovernance::new(kernel, graph).evaluate();
    let dashboard = DashboardBuilder::build(
        &metrics,
        &trends,
        autonomous.compliance,
        &autonomous.actions,
        &autonomous.evolution_plan,
    );
    let reports = ReportingEngine::generate(&dashboard, &metrics, &trends);
    PublishingEngine::publish(&reports)
}

#[test]
fn publication_bundle_is_deterministic_and_multi_audience() {
    let first = bundle();
    assert_eq!(first, bundle());
    assert_eq!(first.artifacts.len(), 2);
    assert!(first
        .artifacts
        .iter()
        .any(|artifact| artifact.audience == "executive"));
    assert!(first
        .artifacts
        .iter()
        .any(|artifact| artifact.audience == "engineering"));
}

#[test]
fn published_artifacts_preserve_evidence_and_content() {
    for artifact in bundle().artifacts {
        assert_eq!(artifact.format, "markdown");
        assert!(artifact.evidence_count > 0);
        assert!(!artifact.content.is_empty());
        assert!(artifact.content.contains("Evidence"));
    }
}
