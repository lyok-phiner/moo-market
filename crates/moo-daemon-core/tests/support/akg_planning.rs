use std::collections::BTreeSet;

use super::{
    akg::{ArchitectureKnowledgeGraph, GraphEdge},
    akg_governance::{GovernanceIntelligence, GovernanceIntelligenceReport, GovernanceRisk},
    akg_insights::{InsightEngine, InsightSeverity},
    aos_kernel::AosKernel,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum InitiativePriority {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EvolutionInitiative {
    pub id: String,
    pub title: String,
    pub priority: InitiativePriority,
    pub rationale: String,
    pub evidence: BTreeSet<GraphEdge>,
    pub source_objects: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvolutionPlan {
    pub initiatives: BTreeSet<EvolutionInitiative>,
    pub source_revision: String,
    pub governance_consistent: bool,
}

pub struct EvolutionPlanner<'a> {
    kernel: &'a AosKernel,
    graph: &'a ArchitectureKnowledgeGraph,
}

impl<'a> EvolutionPlanner<'a> {
    pub fn new(kernel: &'a AosKernel, graph: &'a ArchitectureKnowledgeGraph) -> Self {
        Self { kernel, graph }
    }

    pub fn plan(&self) -> EvolutionPlan {
        let insight_report = InsightEngine::new(self.kernel, self.graph).analyze();
        let governance =
            GovernanceIntelligence::new(self.kernel, self.graph, &insight_report.insights)
                .evaluate();
        self.plan_from_reports(&insight_report.insights, &governance)
    }

    fn plan_from_reports(
        &self,
        insights: &BTreeSet<super::akg_insights::ArchitectureInsight>,
        governance: &GovernanceIntelligenceReport,
    ) -> EvolutionPlan {
        let mut initiatives = BTreeSet::new();
        for recommendation in &governance.recommendations {
            initiatives.insert(EvolutionInitiative {
                id: format!("evolution.{}", recommendation.code.to_lowercase()),
                title: "Resolve governance recommendation".into(),
                priority: match recommendation.risk {
                    GovernanceRisk::Critical => InitiativePriority::Critical,
                    GovernanceRisk::High => InitiativePriority::High,
                    GovernanceRisk::Medium => InitiativePriority::Medium,
                    GovernanceRisk::Low => InitiativePriority::Low,
                },
                rationale: recommendation.action.clone(),
                evidence: recommendation.evidence.clone(),
                source_objects: [recommendation.subject.clone()].into_iter().collect(),
            });
        }
        for insight in insights {
            if insight.severity == InsightSeverity::Warning {
                initiatives.insert(EvolutionInitiative {
                    id: format!("evolution.review.{}", insight.subject.replace('.', "-")),
                    title: "Review architecture conformance".into(),
                    priority: InitiativePriority::Medium,
                    rationale: insight.message.clone(),
                    evidence: insight.evidence.clone(),
                    source_objects: [insight.subject.clone()].into_iter().collect(),
                });
            }
        }
        let source_revision = self
            .kernel
            .baselines
            .iter()
            .filter(|b| b.status == "active")
            .map(|b| b.repository_revision.clone())
            .max()
            .unwrap_or_default();
        EvolutionPlan {
            initiatives,
            source_revision,
            governance_consistent: governance.policy_consistent,
        }
    }
}
