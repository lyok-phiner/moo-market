use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_operating::{ArchitectureOperatingIntelligence, HealthBand},
    aos_kernel::{load_aos_kernel, repo_root},
};

fn report() -> crate::support::akg_operating::OperatingIntelligenceReport {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    ArchitectureOperatingIntelligence::new(kernel, graph).report()
}

#[test]
fn operating_intelligence_is_compliant_and_traceable() {
    let report = report();
    assert_eq!(
        report.compliance,
        crate::support::akg_autonomous::ComplianceState::Compliant
    );
    assert!(report.actions.is_empty());
    assert!(report.evolution_plan.governance_consistent);
    assert!(!report.executive_summary.is_empty());
}

#[test]
fn operational_metrics_are_deterministic_and_evidence_backed() {
    let first = report();
    assert_eq!(first, report());
    assert!(first
        .metrics
        .iter()
        .any(|m| m.id == "aoi.graph.nodes" && m.value > 0));
    assert!(first.metrics.iter().all(|m| !m.evidence.is_empty()));
}

#[test]
fn health_bands_are_ordered() {
    assert!(HealthBand::Healthy < HealthBand::Watch);
    assert!(HealthBand::Watch < HealthBand::AtRisk);
    assert!(HealthBand::AtRisk < HealthBand::Critical);
}
