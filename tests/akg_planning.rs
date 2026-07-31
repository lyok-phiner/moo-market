mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_planning::{EvolutionInitiative, EvolutionPlan, EvolutionPlanner, InitiativePriority},
    aos_kernel::{load_aos_kernel, repo_root},
};

fn plan() -> EvolutionPlan {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    EvolutionPlanner::new(kernel, graph).plan()
}

#[test]
fn evolution_plan_is_traceable_and_deterministic() {
    let first = plan();
    assert_eq!(first, plan());
    assert!(first.governance_consistent);
    assert!(!first.source_revision.is_empty());
}

#[test]
fn accepted_clean_architecture_has_no_unjustified_initiatives() {
    let plan = plan();
    for initiative in &plan.initiatives {
        assert!(!initiative.id.is_empty());
        assert!(!initiative.rationale.is_empty());
        assert!(!initiative.source_objects.is_empty());
    }
}

#[test]
fn initiative_priority_order_is_explicit() {
    assert!(InitiativePriority::Low < InitiativePriority::Medium);
    assert!(InitiativePriority::Medium < InitiativePriority::High);
    assert!(InitiativePriority::High < InitiativePriority::Critical);
}

#[test]
fn initiative_model_preserves_evidence_and_sources() {
    let initiative = EvolutionInitiative {
        id: "evolution.example".into(),
        title: "Example".into(),
        priority: InitiativePriority::Low,
        rationale: "Evidence-backed review".into(),
        evidence: Default::default(),
        source_objects: ["plugin.timeline".into()].into_iter().collect(),
    };
    assert!(initiative.source_objects.contains("plugin.timeline"));
}
