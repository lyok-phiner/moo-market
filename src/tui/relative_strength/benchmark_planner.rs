use super::{
    benchmark_config::{security_key, BenchmarkSource},
    benchmark_validation::ValidatedBenchmarkConfig,
};
use crate::Security;
use std::collections::{BTreeMap, BTreeSet};

/// A planned benchmark assignment for one RS subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSubjectBenchmark {
    pub subject: Security,
    pub benchmark: Security,
    pub source: BenchmarkSource,
}

/// The output of RS request planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsRequestPlan {
    pub subjects: BTreeMap<Security, PlannedSubjectBenchmark>,
    pub unique_benchmarks: BTreeSet<Security>,
    pub required_securities: Vec<Security>,
    pub config_generation: u64,
    pub membership_version: u64,
    pub plan_generation: u64,
}

/// Planner status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RsRequestPlanningStatus {
    Ready(RsRequestPlan),
    WaitingForValidatedConfig,
    InvalidConfig,
    NoSubjects,
}

/// Plan RS requests from a validated benchmark config and eligible subjects.
/// ETF members are excluded as subjects but may appear as benchmark inputs.
pub fn plan_rs_requests(
    subjects: &BTreeSet<Security>,
    validated_config: Option<&ValidatedBenchmarkConfig>,
    plan_generation: u64,
) -> RsRequestPlanningStatus {
    let Some(config) = validated_config else {
        return RsRequestPlanningStatus::WaitingForValidatedConfig;
    };

    let mut plan_subjects = BTreeMap::new();
    let mut unique_benchmarks = BTreeSet::new();

    let mut required_securities = subjects.iter().cloned().collect::<Vec<_>>();
    for subject in subjects {
        // Look for explicit override
        let key = security_key(subject);
        let (benchmark, source) = config
            .overrides
            .get(&key)
            .cloned()
            .map(|benchmark| (benchmark, BenchmarkSource::Explicit))
            .unwrap_or_else(|| (config.default_benchmark.clone(), BenchmarkSource::Default));
        let resolved = PlannedSubjectBenchmark {
            subject: subject.clone(),
            benchmark,
            source,
        };
        unique_benchmarks.insert(resolved.benchmark.clone());
        required_securities.push(resolved.benchmark.clone());
        plan_subjects.insert(subject.clone(), resolved);
    }

    if plan_subjects.is_empty() {
        return RsRequestPlanningStatus::NoSubjects;
    }

    required_securities.sort();
    required_securities.dedup();
    RsRequestPlanningStatus::Ready(RsRequestPlan {
        subjects: plan_subjects,
        unique_benchmarks,
        required_securities,
        config_generation: config.config_generation,
        membership_version: config.membership_version,
        plan_generation,
    })
}

/// Deterministic identity for plan cache/no-op detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsPlanInputIdentity {
    pub subject_universe_hash: u64,
    pub config_generation: u64,
    pub membership_version: u64,
}

/// Compute input identity from subjects and validated config.
pub fn compute_plan_input_identity(
    subjects: &BTreeSet<Security>,
    config: &ValidatedBenchmarkConfig,
) -> RsPlanInputIdentity {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for s in subjects {
        s.hash(&mut hasher);
    }
    RsPlanInputIdentity {
        subject_universe_hash: hasher.finish(),
        config_generation: config.config_generation,
        membership_version: config.membership_version,
    }
}
