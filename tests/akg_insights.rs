mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_insights::{InsightEngine, InsightSeverity},
    aos_kernel::{load_aos_kernel, repo_root},
};

fn report() -> support::akg_insights::DecisionSupportReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    InsightEngine::new(kernel, graph).analyze()
}

#[test]
fn accepted_timeline_plugin_has_traceability_insight() {
    let report = report();
    let insight = report
        .insights
        .iter()
        .find(|insight| insight.subject == "plugin.timeline")
        .unwrap();
    assert_eq!(insight.code, "AKG-PLUGIN-TRACEABLE");
    assert_eq!(insight.severity, InsightSeverity::Info);
    assert!(!insight.evidence.is_empty());
}

#[test]
fn specification_impact_assessments_are_generated() {
    let report = report();
    let impact = report
        .impact_assessments
        .iter()
        .find(|impact| impact.subject == "spec.timeline.behavior")
        .unwrap();
    assert!(impact
        .affected_nodes
        .iter()
        .any(|node| node.id == "authority.timeline.historical-baseline"));
    assert!(!impact.recommendation.is_empty());
}

#[test]
fn insight_report_is_deterministic_and_governance_consistent() {
    let first = report();
    let second = report();
    assert_eq!(first, second);
    assert!(first.governance_consistent);
    assert!(!first
        .insights
        .iter()
        .any(|insight| insight.severity == InsightSeverity::Critical));
}
