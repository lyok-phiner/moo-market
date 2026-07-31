use std::collections::BTreeSet;

use super::{
    akg::{ArchitectureKnowledgeGraph, GraphEdge},
    akg_insights::{ArchitectureInsight, InsightSeverity},
    aos_kernel::AosKernel,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum GovernanceRisk {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceRecommendation {
    pub code: String,
    pub subject: String,
    pub risk: GovernanceRisk,
    pub action: String,
    pub evidence: BTreeSet<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernanceIntelligenceReport {
    pub recommendations: BTreeSet<GovernanceRecommendation>,
    pub evaluated_insights: BTreeSet<ArchitectureInsight>,
    pub policy_consistent: bool,
}

pub struct GovernanceIntelligence<'a> {
    kernel: &'a AosKernel,
    graph: &'a ArchitectureKnowledgeGraph,
    insights: &'a BTreeSet<ArchitectureInsight>,
}

impl<'a> GovernanceIntelligence<'a> {
    pub fn new(
        kernel: &'a AosKernel,
        graph: &'a ArchitectureKnowledgeGraph,
        insights: &'a BTreeSet<ArchitectureInsight>,
    ) -> Self {
        Self {
            kernel,
            graph,
            insights,
        }
    }

    pub fn evaluate(&self) -> GovernanceIntelligenceReport {
        let mut recommendations = BTreeSet::new();
        for insight in self.insights {
            match insight.severity {
                InsightSeverity::Critical => {
                    recommendations.insert(GovernanceRecommendation {
                        code: "GOV-CRITICAL-REMEDIATION".into(),
                        subject: insight.subject.clone(),
                        risk: GovernanceRisk::Critical,
                        action: "block acceptance and assign an owning authority before proceeding"
                            .into(),
                        evidence: insight.evidence.clone(),
                    });
                }
                InsightSeverity::Warning => {
                    recommendations.insert(GovernanceRecommendation {
                        code: "GOV-REVIEW-REQUIRED".into(),
                        subject: insight.subject.clone(),
                        risk: GovernanceRisk::Medium,
                        action: "review lifecycle and conformance evidence before promotion".into(),
                        evidence: insight.evidence.clone(),
                    });
                }
                InsightSeverity::Info => {}
            }
        }
        for plugin in &self.kernel.plugins {
            if plugin.status == "accepted" {
                let owns = self
                    .graph
                    .edges
                    .iter()
                    .any(|edge| edge.from == plugin.id && edge.relation == "owns");
                if !owns {
                    recommendations.insert(GovernanceRecommendation {
                        code: "GOV-ACCEPTED-PLUGIN-OWNERSHIP".into(),
                        subject: plugin.id.clone(),
                        risk: GovernanceRisk::High,
                        action:
                            "restore projected ownership relationships before relying on acceptance"
                                .into(),
                        evidence: BTreeSet::new(),
                    });
                }
            }
        }
        GovernanceIntelligenceReport {
            policy_consistent: recommendations.is_empty()
                && self.graph.validate(self.kernel).is_empty(),
            recommendations,
            evaluated_insights: self.insights.clone(),
        }
    }
}
