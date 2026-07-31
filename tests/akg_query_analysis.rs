mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_query::GraphQuery,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn query() -> GraphQuery<'static> {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    GraphQuery::new(graph)
}

#[test]
fn timeline_authority_query_is_traceable() {
    let q = query();
    let authorities = q.authorities_for_plugin("plugin.timeline");
    assert!(authorities
        .iter()
        .any(|node| node.id == "authority.timeline.historical-baseline"));
    let implementations =
        q.implementation_paths_for_authority("authority.timeline.historical-baseline");
    assert!(implementations
        .iter()
        .any(|node| node.id == "src/timeline_normalization.rs"));
}

#[test]
fn relationship_traversal_is_directional_and_deterministic() {
    let q = query();
    let outgoing = q.outgoing("plugin.timeline", Some("owns"));
    let incoming = q.incoming("authority.timeline.historical-baseline", Some("owns"));
    assert!(outgoing
        .nodes
        .iter()
        .any(|node| node.id == "authority.timeline.historical-baseline"));
    assert!(incoming
        .nodes
        .iter()
        .any(|node| node.id == "plugin.timeline"));
    assert_eq!(outgoing, q.outgoing("plugin.timeline", Some("owns")));
}

#[test]
fn impact_and_dependency_queries_are_read_only() {
    let q = query();
    let impact = q.impact_of("spec.timeline.behavior");
    assert!(impact
        .nodes
        .iter()
        .any(|node| node.id == "authority.timeline.historical-baseline"));
    let closure = q.dependency_closure("plugin.timeline");
    assert!(closure
        .nodes
        .iter()
        .any(|node| node.id == "authority.timeline.historical-baseline"));
}

#[test]
fn unknown_query_returns_empty_result() {
    let q = query();
    assert!(q.outgoing("missing", None).nodes.is_empty());
    assert!(q.incoming("missing", None).edges.is_empty());
    assert!(q.impact_of("missing").edges.is_empty());
}
