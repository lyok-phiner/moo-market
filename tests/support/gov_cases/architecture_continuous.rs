use crate::support::{
    akg::ArchitectureKnowledgeGraph,
    akg_continuous::ContinuousIntelligence,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn state(count: u64) -> crate::support::akg_continuous::ContinuousIntelligenceState {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    ContinuousIntelligence::run(kernel, graph, count)
}

#[test]
fn continuous_refresh_is_deterministic_and_evidence_continuous() {
    let first = state(3);
    assert_eq!(first, state(3));
    assert_eq!(first.refreshes.len(), 3);
    assert!(first
        .refreshes
        .iter()
        .all(|refresh| !refresh.evidence_revision.is_empty()));
    assert_eq!(
        first.refreshes[1].trend.direction,
        crate::support::akg_trends::TrendDirection::Stable
    );
}

#[test]
fn refresh_sequences_are_monotonic_and_read_only() {
    let state = state(5);
    let sequences: Vec<_> = state
        .refreshes
        .iter()
        .map(|refresh| refresh.sequence)
        .collect();
    assert_eq!(sequences, vec![0, 1, 2, 3, 4]);
    assert!(state
        .refreshes
        .iter()
        .all(|refresh| refresh.snapshot.health_score <= 100));
}
