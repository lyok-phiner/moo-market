use std::collections::BTreeSet;

use super::akg_operations::OperationsReport;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CoordinationStep {
    pub workflow: String,
    pub order: u64,
    pub action: String,
    pub evidence: BTreeSet<String>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoordinationReport {
    pub steps: Vec<CoordinationStep>,
    pub synchronized: bool,
}

pub struct OperationalCoordination;

impl OperationalCoordination {
    pub fn coordinate(operations: &OperationsReport) -> CoordinationReport {
        let mut steps = Vec::new();
        let mut order = 0;
        for workflow in &operations.workflows {
            for action in &workflow.steps {
                steps.push(CoordinationStep {
                    workflow: workflow.id.clone(),
                    order,
                    action: action.clone(),
                    evidence: workflow.evidence.clone(),
                    read_only: workflow.read_only,
                });
                order += 1;
            }
        }
        CoordinationReport {
            synchronized: operations.deterministic
                && steps
                    .iter()
                    .all(|step| step.read_only && !step.evidence.is_empty()),
            steps,
        }
    }
}
