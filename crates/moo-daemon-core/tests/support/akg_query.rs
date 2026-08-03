use std::collections::{BTreeSet, VecDeque};

use super::akg::{ArchitectureKnowledgeGraph, GraphEdge, GraphNode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryResult {
    pub nodes: BTreeSet<GraphNode>,
    pub edges: BTreeSet<GraphEdge>,
}

impl QueryResult {
    pub fn empty() -> Self {
        Self {
            nodes: BTreeSet::new(),
            edges: BTreeSet::new(),
        }
    }
}

pub struct GraphQuery<'a> {
    graph: &'a ArchitectureKnowledgeGraph,
}

impl<'a> GraphQuery<'a> {
    pub fn new(graph: &'a ArchitectureKnowledgeGraph) -> Self {
        Self { graph }
    }

    pub fn node(&self, id: &str) -> Option<&'a GraphNode> {
        self.graph.nodes.iter().find(|node| node.id == id)
    }

    pub fn outgoing(&self, id: &str, relation: Option<&str>) -> QueryResult {
        self.graph
            .edges
            .iter()
            .filter(|edge| edge.from == id && relation.is_none_or(|r| edge.relation == r))
            .fold(QueryResult::empty(), |mut result, edge| {
                result.edges.insert(edge.clone());
                if let Some(node) = self.node(&edge.to) {
                    result.nodes.insert(node.clone());
                }
                result
            })
    }

    pub fn incoming(&self, id: &str, relation: Option<&str>) -> QueryResult {
        self.graph
            .edges
            .iter()
            .filter(|edge| edge.to == id && relation.is_none_or(|r| edge.relation == r))
            .fold(QueryResult::empty(), |mut result, edge| {
                result.edges.insert(edge.clone());
                if let Some(node) = self.node(&edge.from) {
                    result.nodes.insert(node.clone());
                }
                result
            })
    }

    pub fn traverse(&self, start: &str, relation: Option<&str>) -> QueryResult {
        let mut result = QueryResult::empty();
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([start.to_string()]);
        while let Some(id) = queue.pop_front() {
            if !seen.insert(id.clone()) {
                continue;
            }
            for edge in self
                .graph
                .edges
                .iter()
                .filter(|edge| edge.from == id && relation.is_none_or(|r| edge.relation == r))
            {
                result.edges.insert(edge.clone());
                if let Some(node) = self.node(&edge.to) {
                    if result.nodes.insert(node.clone()) {
                        queue.push_back(node.id.clone());
                    }
                }
            }
        }
        result
    }

    pub fn authorities_for_plugin(&self, plugin: &str) -> BTreeSet<GraphNode> {
        self.outgoing(plugin, Some("owns"))
            .nodes
            .into_iter()
            .filter(|node| node.kind == "authority")
            .collect()
    }

    pub fn implementation_paths_for_authority(&self, authority: &str) -> BTreeSet<GraphNode> {
        self.outgoing(authority, Some("implemented_by"))
            .nodes
            .into_iter()
            .collect()
    }

    pub fn impact_of(&self, id: &str) -> QueryResult {
        self.incoming(id, None)
    }

    pub fn dependency_closure(&self, id: &str) -> QueryResult {
        self.traverse(id, None)
    }
}
