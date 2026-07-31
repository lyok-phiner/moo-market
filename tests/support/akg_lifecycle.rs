use std::collections::BTreeSet;

use super::{
    akg_coordination::CoordinationReport, akg_excellence::ExcellenceReport,
    akg_execution::ExecutionAssuranceReport, akg_observability::ObservabilityReport,
    akg_optimization::OptimizationReport, akg_scheduling::Schedule,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum LifecycleStage {
    Planned,
    Coordinated,
    Scheduled,
    Assured,
    Observed,
    Optimized,
    Excellent,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LifecycleCheckpoint {
    pub stage: LifecycleStage,
    pub passed: bool,
    pub evidence: BTreeSet<String>,
    pub authority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleReport {
    pub checkpoints: Vec<LifecycleCheckpoint>,
    pub complete: bool,
    pub summary: String,
}

pub struct ArchitectureLifecycle;

impl ArchitectureLifecycle {
    pub fn evaluate(
        coordination: &CoordinationReport,
        schedule: &Schedule,
        assurance: &ExecutionAssuranceReport,
        observability: &ObservabilityReport,
        optimization: &OptimizationReport,
        excellence: &ExcellenceReport,
    ) -> LifecycleReport {
        let evidence = |values: BTreeSet<String>| LifecycleCheckpoint {
            stage: LifecycleStage::Planned,
            passed: true,
            evidence: values,
            authority: "AOS Kernel".into(),
        };
        let mut checkpoints = Vec::new();
        checkpoints.push(LifecycleCheckpoint {
            stage: LifecycleStage::Planned,
            passed: true,
            evidence: BTreeSet::from(["aoi.planning".into()]),
            authority: "AOS Kernel".into(),
        });
        checkpoints.push(LifecycleCheckpoint {
            stage: LifecycleStage::Coordinated,
            passed: coordination.synchronized,
            evidence: coordination
                .steps
                .iter()
                .flat_map(|step| step.evidence.iter().cloned())
                .collect(),
            authority: "AOS Kernel".into(),
        });
        checkpoints.push(LifecycleCheckpoint {
            stage: LifecycleStage::Scheduled,
            passed: schedule.deterministic,
            evidence: schedule
                .steps
                .iter()
                .flat_map(|step| step.evidence.iter().cloned())
                .collect(),
            authority: "AOS Kernel".into(),
        });
        checkpoints.push(LifecycleCheckpoint {
            stage: LifecycleStage::Assured,
            passed: assurance.ready,
            evidence: assurance
                .checks
                .iter()
                .flat_map(|check| check.evidence.iter().cloned())
                .collect(),
            authority: "AOS Kernel".into(),
        });
        checkpoints.push(LifecycleCheckpoint {
            stage: LifecycleStage::Observed,
            passed: observability.healthy,
            evidence: observability
                .observations
                .iter()
                .flat_map(|observation| observation.evidence.iter().cloned())
                .collect(),
            authority: "AOS Kernel".into(),
        });
        checkpoints.push(LifecycleCheckpoint {
            stage: LifecycleStage::Optimized,
            passed: optimization.ready,
            evidence: if optimization.recommendations.is_empty() {
                observability
                    .observations
                    .iter()
                    .flat_map(|observation| observation.evidence.iter().cloned())
                    .collect()
            } else {
                optimization
                    .recommendations
                    .iter()
                    .flat_map(|recommendation| recommendation.evidence.iter().cloned())
                    .collect()
            },
            authority: "AOS Kernel".into(),
        });
        checkpoints.push(LifecycleCheckpoint {
            stage: LifecycleStage::Excellent,
            passed: excellence.excellent,
            evidence: excellence
                .dimensions
                .iter()
                .flat_map(|dimension| dimension.evidence.iter().cloned())
                .collect(),
            authority: "AOS Kernel".into(),
        });
        let _ = evidence;
        let complete = checkpoints
            .iter()
            .all(|checkpoint| checkpoint.passed && !checkpoint.evidence.is_empty());
        LifecycleReport {
            checkpoints,
            complete,
            summary: if complete {
                "Architecture Intelligence lifecycle is complete and evidence-continuous.".into()
            } else {
                "Architecture Intelligence lifecycle requires remediation.".into()
            },
        }
    }
}
