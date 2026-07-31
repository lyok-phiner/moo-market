use std::collections::BTreeSet;

use super::{
    akg::{ArchitectureKnowledgeGraph, GraphEdge, GraphNode},
    akg_query::GraphQuery,
    aos_kernel::AosKernel,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum InsightSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArchitectureInsight {
    pub code: String,
    pub severity: InsightSeverity,
    pub subject: String,
    pub message: String,
    pub evidence: BTreeSet<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImpactAssessment {
    pub subject: String,
    pub affected_nodes: BTreeSet<GraphNode>,
    pub affected_edges: BTreeSet<GraphEdge>,
    pub recommendation: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionSupportReport {
    pub insights: BTreeSet<ArchitectureInsight>,
    pub impact_assessments: BTreeSet<ImpactAssessment>,
    pub governance_consistent: bool,
}

pub struct InsightEngine<'a> {
    kernel: &'a AosKernel,
    graph: &'a ArchitectureKnowledgeGraph,
}

impl<'a> InsightEngine<'a> {
    pub fn new(kernel: &'a AosKernel, graph: &'a ArchitectureKnowledgeGraph) -> Self {
        Self { kernel, graph }
    }

    pub fn analyze(&self) -> DecisionSupportReport {
        let query = GraphQuery::new(self.graph);
        let mut insights = BTreeSet::new();
        let mut impacts = BTreeSet::new();

        for plugin in &self.kernel.plugins {
            let owned = query.outgoing(&plugin.id, Some("owns"));
            let severity = if plugin.status == "accepted" && owned.nodes.is_empty() {
                InsightSeverity::Critical
            } else if plugin.status == "accepted" {
                InsightSeverity::Info
            } else {
                InsightSeverity::Warning
            };
            let code = if plugin.status == "accepted" && owned.nodes.is_empty() {
                "AKG-PLUGIN-DISCONNECTED"
            } else if plugin.status == "accepted" {
                "AKG-PLUGIN-TRACEABLE"
            } else {
                "AKG-PLUGIN-PROPOSED"
            };
            insights.insert(ArchitectureInsight {
                code: code.into(),
                severity,
                subject: plugin.id.clone(),
                message: if plugin.status == "accepted" {
                    "accepted plugin has projected governance relationships".into()
                } else {
                    "plugin is not accepted and requires explicit conformance before promotion"
                        .into()
                },
                evidence: owned.edges,
            });
        }

        for authority in &self.kernel.authorities {
            let implementations = query.implementation_paths_for_authority(&authority.id);
            if implementations.is_empty() {
                insights.insert(ArchitectureInsight {
                    code: "AKG-AUTHORITY-NO-IMPLEMENTATION".into(),
                    severity: InsightSeverity::Critical,
                    subject: authority.id.clone(),
                    message: "authority has no projected implementation path".into(),
                    evidence: BTreeSet::new(),
                });
            }
        }

        for specification in &self.kernel.specifications {
            let impact = query.impact_of(&specification.id);
            impacts.insert(ImpactAssessment {
                subject: specification.id.clone(),
                affected_nodes: impact.nodes,
                affected_edges: impact.edges.clone(),
                recommendation:
                    "review affected authorities and gates before changing this specification"
                        .into(),
            });
        }

        let governance_consistent = self.graph.validate(self.kernel).is_empty()
            && !insights
                .iter()
                .any(|insight| insight.severity == InsightSeverity::Critical);
        DecisionSupportReport {
            insights,
            impact_assessments: impacts,
            governance_consistent,
        }
    }
}
