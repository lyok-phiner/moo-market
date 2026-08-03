use std::collections::BTreeSet;

use super::aos_kernel::AosKernel;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GraphNode {
    pub id: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GraphEdge {
    pub from: String,
    pub relation: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchitectureKnowledgeGraph {
    pub nodes: BTreeSet<GraphNode>,
    pub edges: BTreeSet<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionDelta {
    pub added_nodes: BTreeSet<GraphNode>,
    pub removed_nodes: BTreeSet<GraphNode>,
    pub added_edges: BTreeSet<GraphEdge>,
    pub removed_edges: BTreeSet<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphValidationError {
    pub code: &'static str,
    pub object: String,
    pub message: String,
}

impl ArchitectureKnowledgeGraph {
    pub fn project(kernel: &AosKernel) -> Self {
        let mut graph = Self {
            nodes: BTreeSet::new(),
            edges: BTreeSet::new(),
        };
        for item in &kernel.plugins {
            graph.node(&item.id, &item.kind);
        }
        for item in &kernel.specifications {
            graph.node(&item.id, &item.kind);
        }
        for item in &kernel.authorities {
            graph.node(&item.id, &item.kind);
        }
        for item in &kernel.registries {
            graph.node(&item.id, &item.kind);
        }
        for item in &kernel.scanners {
            graph.node(&item.id, &item.kind);
        }
        for item in &kernel.baselines {
            graph.node(&item.id, &item.kind);
        }
        for item in &kernel.gates {
            graph.node(&item.id, &item.kind);
        }

        for plugin in &kernel.plugins {
            for target in plugin
                .authorities
                .iter()
                .chain(&plugin.registries)
                .chain(&plugin.scanners)
                .chain(&plugin.baselines)
                .chain(&plugin.gates)
            {
                graph.edge(&plugin.id, "owns", target);
            }
            graph.edge(&plugin.id, "conforms_to", &plugin.charter_specification);
            for target in &plugin.behavioral_specifications {
                graph.edge(&plugin.id, "specified_by", target);
            }
        }
        for specification in &kernel.specifications {
            for target in &specification.governs {
                graph.edge(&specification.id, "governs", target);
            }
            for target in &specification.conforms_to {
                graph.edge(&specification.id, "conforms_to", target);
            }
        }
        for authority in &kernel.authorities {
            graph.edge(&authority.id, "owns", &authority.plugin);
            graph.edge(&authority.id, "specified_by", &authority.specification);
            for target in &authority.implementation_paths {
                graph.node(target, "runtime-component");
                graph.edge(&authority.id, "implemented_by", target);
            }
        }
        for registry in &kernel.registries {
            if !registry.scanner.is_empty() {
                graph.edge(&registry.id, "validated_by", &registry.scanner);
            }
        }
        for scanner in &kernel.scanners {
            for target in &scanner.validates_registries {
                graph.edge(&scanner.id, "validates", target);
            }
        }
        for baseline in &kernel.baselines {
            graph.edge(&baseline.id, "derived_from", &baseline.scanner);
            if !baseline.source_baseline.is_empty() {
                graph.node(&baseline.source_baseline, "evidence");
                graph.edge(&baseline.id, "replaces", &baseline.source_baseline);
            }
        }
        for gate in &kernel.gates {
            graph.edge(&gate.id, "specified_by", &gate.specification);
        }
        graph
    }

    fn node(&mut self, id: &str, kind: &str) {
        self.nodes.insert(GraphNode {
            id: id.into(),
            kind: kind.into(),
        });
    }
    fn edge(&mut self, from: &str, relation: &str, to: &str) {
        self.edges.insert(GraphEdge {
            from: from.into(),
            relation: relation.into(),
            to: to.into(),
        });
    }

    pub fn validate(&self, kernel: &AosKernel) -> Vec<GraphValidationError> {
        let ids: BTreeSet<_> = self.nodes.iter().map(|node| node.id.as_str()).collect();
        let mut errors = Vec::new();
        for edge in &self.edges {
            if !ids.contains(edge.from.as_str()) {
                errors.push(GraphValidationError {
                    code: "MissingSource",
                    object: edge.from.clone(),
                    message: edge.relation.clone(),
                });
            }
            if !ids.contains(edge.to.as_str()) {
                errors.push(GraphValidationError {
                    code: "MissingTarget",
                    object: edge.to.clone(),
                    message: edge.relation.clone(),
                });
            }
        }
        let expected = Self::project(kernel);
        if self.nodes != expected.nodes {
            errors.push(GraphValidationError {
                code: "NodeProjectionMismatch",
                object: "graph".into(),
                message: "nodes differ from AOS projection".into(),
            });
        }
        if self.edges != expected.edges {
            errors.push(GraphValidationError {
                code: "EdgeProjectionMismatch",
                object: "graph".into(),
                message: "edges differ from AOS projection".into(),
            });
        }
        errors
            .sort_by(|a, b| (a.code, &a.object, &a.message).cmp(&(b.code, &b.object, &b.message)));
        errors
    }

    pub fn delta(&self, previous: &Self) -> ProjectionDelta {
        ProjectionDelta {
            added_nodes: self.nodes.difference(&previous.nodes).cloned().collect(),
            removed_nodes: previous.nodes.difference(&self.nodes).cloned().collect(),
            added_edges: self.edges.difference(&previous.edges).cloned().collect(),
            removed_edges: previous.edges.difference(&self.edges).cloned().collect(),
        }
    }
}
