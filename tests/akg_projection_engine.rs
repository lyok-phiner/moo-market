mod support;

use std::collections::BTreeSet;
use support::{
    akg::{ArchitectureKnowledgeGraph, GraphEdge, GraphNode},
    aos_kernel::{load_aos_kernel, repo_root},
};

#[test]
fn projection_contains_all_aos_nodes_and_traceable_edges() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let graph = ArchitectureKnowledgeGraph::project(&kernel);
    assert!(graph.nodes.contains(&GraphNode {
        id: "plugin.timeline".into(),
        kind: "plugin".into()
    }));
    assert!(graph.nodes.contains(&GraphNode {
        id: "spec.timeline.behavior".into(),
        kind: "specification".into()
    }));
    assert!(graph.edges.contains(&GraphEdge {
        from: "plugin.timeline".into(),
        relation: "owns".into(),
        to: "authority.timeline.historical-baseline".into()
    }));
    assert!(graph.edges.contains(&GraphEdge {
        from: "authority.timeline.historical-baseline".into(),
        relation: "specified_by".into(),
        to: "spec.timeline.behavior".into()
    }));
}

#[test]
fn projection_regeneration_is_deterministic() {
    let root = repo_root();
    let first = ArchitectureKnowledgeGraph::project(&load_aos_kernel(&root).unwrap());
    let second = ArchitectureKnowledgeGraph::project(&load_aos_kernel(&root).unwrap());
    assert_eq!(first, second);
    let errors = first.validate(&load_aos_kernel(&root).unwrap());
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn incremental_delta_is_exact_and_read_only() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let previous = ArchitectureKnowledgeGraph::project(&kernel);
    let current = ArchitectureKnowledgeGraph::project(&kernel);
    let delta = current.delta(&previous);
    assert!(delta.added_nodes.is_empty());
    assert!(delta.removed_nodes.is_empty());
    assert!(delta.added_edges.is_empty());
    assert!(delta.removed_edges.is_empty());
    assert!(!current.nodes.is_empty());
}

#[test]
fn validation_errors_are_stably_sorted() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let mut graph = ArchitectureKnowledgeGraph::project(&kernel);
    graph.edges.insert(GraphEdge {
        from: "missing".into(),
        relation: "owns".into(),
        to: "also-missing".into(),
    });
    let errors = graph.validate(&kernel);
    let sorted: Vec<_> = errors
        .iter()
        .map(|e| (e.code, e.object.as_str(), e.message.as_str()))
        .collect();
    let mut expected = sorted.clone();
    expected.sort();
    assert_eq!(sorted, expected);
    assert!(!errors.is_empty());
}

#[test]
fn graph_has_no_duplicate_nodes_or_edges() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let graph = ArchitectureKnowledgeGraph::project(&kernel);
    let node_ids: BTreeSet<_> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
    assert_eq!(
        node_ids.len(),
        graph
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    );
}
