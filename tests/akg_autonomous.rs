mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_autonomous::{AutonomousGovernance, ComplianceState},
    aos_kernel::{load_aos_kernel, repo_root},
};

fn result() -> support::akg_autonomous::AutonomousGovernanceResult {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    AutonomousGovernance::new(kernel, graph).evaluate()
}

#[test]
fn accepted_repository_is_compliant_without_actions() {
    let result = result();
    assert_eq!(result.compliance, ComplianceState::Compliant);
    assert!(result.actions.is_empty());
    assert!(result.evolution_plan.governance_consistent);
}

#[test]
fn autonomous_evaluation_is_deterministic_and_traceable() {
    let first = result();
    assert_eq!(first, result());
    for action in &first.actions {
        assert!(!action.id.is_empty());
        assert!(!action.subject.is_empty());
        assert!(!action.action.is_empty());
    }
}

#[test]
fn compliance_states_are_explicit() {
    assert_ne!(ComplianceState::Compliant, ComplianceState::ReviewRequired);
    assert_ne!(
        ComplianceState::ReviewRequired,
        ComplianceState::NonCompliant
    );
}
