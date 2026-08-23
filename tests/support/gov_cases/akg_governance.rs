use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_governance::{GovernanceIntelligence, GovernanceRisk},
    akg_insights::InsightEngine,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn report() -> crate::support::akg_governance::GovernanceIntelligenceReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let insights = Box::leak(Box::new(InsightEngine::new(kernel, graph).analyze()));
    GovernanceIntelligence::new(kernel, graph, &insights.insights).evaluate()
}

#[test]
fn accepted_timeline_governance_is_policy_consistent() {
    let report = report();
    assert!(report.policy_consistent);
    assert!(report.recommendations.is_empty());
    assert!(report
        .evaluated_insights
        .iter()
        .any(|insight| insight.subject == "plugin.timeline"));
}

#[test]
fn governance_evaluation_is_deterministic() {
    assert_eq!(report(), report());
}

#[test]
fn risk_levels_are_explicit_and_ordered() {
    assert!(GovernanceRisk::Low < GovernanceRisk::Medium);
    assert!(GovernanceRisk::Medium < GovernanceRisk::High);
    assert!(GovernanceRisk::High < GovernanceRisk::Critical);
}
