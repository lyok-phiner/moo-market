mod support;

use support::{
    akg::ArchitectureKnowledgeGraph, akg_autonomous::AutonomousGovernance,
    akg_dashboard::DashboardBuilder, akg_metrics::MetricsFramework,
    akg_operating::ArchitectureOperatingIntelligence, akg_trends::TrendAnalyzer,
    aos_kernel::load_aos_kernel, aos_kernel::repo_root,
};

fn dashboard() -> support::akg_dashboard::ArchitectureDashboard {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let metrics = MetricsFramework::new(kernel, graph).snapshot();
    let trends = TrendAnalyzer::compare(&metrics, &metrics);
    let autonomous = AutonomousGovernance::new(kernel, graph).evaluate();
    let _operating = ArchitectureOperatingIntelligence::new(kernel, graph).report();
    DashboardBuilder::build(
        &metrics,
        &trends,
        autonomous.compliance,
        &autonomous.actions,
        &autonomous.evolution_plan,
    )
}

#[test]
fn dashboard_is_deterministic_and_complete() {
    let first = dashboard();
    assert_eq!(first, dashboard());
    assert!(!first.kpis.is_empty());
    assert!(!first.executive_summary.is_empty());
    assert_eq!(first.action_count, 0);
}

#[test]
fn dashboard_kpis_preserve_trends_and_evidence() {
    let dashboard = dashboard();
    assert!(dashboard.kpis.iter().all(|kpi| kpi.trend.is_some()));
    assert!(dashboard.kpis.iter().all(|kpi| !kpi.evidence.is_empty()));
    assert_eq!(dashboard.health_score, 100);
}
