mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_autonomous::AutonomousGovernance,
    akg_dashboard::DashboardBuilder,
    akg_metrics::MetricsFramework,
    akg_reporting::ReportingEngine,
    akg_trends::TrendAnalyzer,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn reports() -> support::akg_reporting::IntelligenceReports {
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
    ReportingEngine::generate(&dashboard, &metrics, &trends)
}

#[test]
fn executive_and_engineering_reports_are_deterministic() {
    let first = reports();
    assert_eq!(first, reports());
    assert_eq!(first.executive.health_score, 100);
    assert!(!first.executive.summary.is_empty());
    assert!(!first.engineering.metrics.is_empty());
}

#[test]
fn reports_preserve_evidence_traceability() {
    let reports = reports();
    assert!(!reports.executive.evidence.is_empty());
    assert!(!reports.engineering.evidence.is_empty());
    assert!(reports
        .engineering
        .evidence
        .iter()
        .flat_map(|evidence| evidence.references.iter())
        .any(|reference| reference == "aos.plugins" || reference == "akg.nodes"));
}
