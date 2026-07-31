use std::collections::BTreeSet;

use super::{
    akg::ArchitectureKnowledgeGraph,
    akg_governance::{GovernanceIntelligence, GovernanceRecommendation, GovernanceRisk},
    akg_planning::{EvolutionPlan, EvolutionPlanner},
    aos_kernel::AosKernel,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ComplianceState {
    Compliant,
    ReviewRequired,
    NonCompliant,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GovernanceAction {
    pub id: String,
    pub subject: String,
    pub risk: GovernanceRisk,
    pub action: String,
    pub evidence_references: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomousGovernanceResult {
    pub compliance: ComplianceState,
    pub actions: BTreeSet<GovernanceAction>,
    pub evolution_plan: EvolutionPlan,
}

pub struct AutonomousGovernance<'a> {
    kernel: &'a AosKernel,
    graph: &'a ArchitectureKnowledgeGraph,
}

impl<'a> AutonomousGovernance<'a> {
    pub fn new(kernel: &'a AosKernel, graph: &'a ArchitectureKnowledgeGraph) -> Self {
        Self { kernel, graph }
    }

    pub fn evaluate(&self) -> AutonomousGovernanceResult {
        let insights = super::akg_insights::InsightEngine::new(self.kernel, self.graph).analyze();
        let governance =
            GovernanceIntelligence::new(self.kernel, self.graph, &insights.insights).evaluate();
        let actions: BTreeSet<GovernanceAction> = governance
            .recommendations
            .iter()
            .map(action_from_recommendation)
            .collect();
        let compliance = if !governance.policy_consistent {
            ComplianceState::NonCompliant
        } else if actions.is_empty() {
            ComplianceState::Compliant
        } else {
            ComplianceState::ReviewRequired
        };
        AutonomousGovernanceResult {
            compliance,
            actions,
            evolution_plan: EvolutionPlanner::new(self.kernel, self.graph).plan(),
        }
    }
}

fn action_from_recommendation(recommendation: &GovernanceRecommendation) -> GovernanceAction {
    GovernanceAction {
        id: format!("action.{}", recommendation.code.to_lowercase()),
        subject: recommendation.subject.clone(),
        risk: recommendation.risk.clone(),
        action: recommendation.action.clone(),
        evidence_references: recommendation
            .evidence
            .iter()
            .map(|edge| format!("{}:{}:{}", edge.from, edge.relation, edge.to))
            .collect(),
    }
}
