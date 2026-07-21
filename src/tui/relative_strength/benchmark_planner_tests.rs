use super::benchmark::*;
use crate::{Market, Security};
use std::collections::{BTreeMap, BTreeSet};

fn qqq() -> Security {
    Security::new(Market::Us, "QQQ")
}
fn aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}
fn msft() -> Security {
    Security::new(Market::Us, "MSFT")
}
fn nvda() -> Security {
    Security::new(Market::Us, "NVDA")
}
fn igv() -> Security {
    Security::new(Market::Us, "IGV")
}
fn soxx() -> Security {
    Security::new(Market::Us, "SOXX")
}

fn empty_config() -> ValidatedBenchmarkConfig {
    ValidatedBenchmarkConfig {
        default_benchmark: qqq(),
        overrides: BTreeMap::new(),
        config_generation: 1,
        membership_version: 0,
        validation_generation: 1,
        validated_at: std::time::Instant::now(),
    }
}

fn config_with_overrides(ov: Vec<(&str, Security)>) -> ValidatedBenchmarkConfig {
    let mut overrides = BTreeMap::new();
    for (k, v) in ov {
        overrides.insert(k.to_string(), v);
    }
    ValidatedBenchmarkConfig {
        default_benchmark: qqq(),
        overrides,
        config_generation: 2,
        membership_version: 1,
        validation_generation: 2,
        validated_at: std::time::Instant::now(),
    }
}

#[test]
fn empty_subjects_returns_no_subjects() {
    let subjects = BTreeSet::new();
    let status = plan_rs_requests(&subjects, Some(&empty_config()), 1);
    assert_eq!(status, RsRequestPlanningStatus::NoSubjects);
}

#[test]
fn no_config_returns_waiting() {
    let mut subjects = BTreeSet::new();
    subjects.insert(aapl());
    let status = plan_rs_requests(&subjects, None, 1);
    assert_eq!(status, RsRequestPlanningStatus::WaitingForValidatedConfig);
}

#[test]
fn one_default_subject_resolves_qqq() {
    let mut subjects = BTreeSet::new();
    subjects.insert(aapl());
    let status = plan_rs_requests(&subjects, Some(&empty_config()), 1);
    match &status {
        RsRequestPlanningStatus::Ready(plan) => {
            assert_eq!(plan.subjects.len(), 1);
            let entry = plan.subjects.get(&aapl()).unwrap();
            assert_eq!(entry.benchmark, qqq());
            assert_eq!(entry.source, BenchmarkSource::Default);
        }
        _ => panic!("expected Ready"),
    }
}

#[test]
fn multiple_defaults_one_unique_qqq() {
    let mut subjects = BTreeSet::new();
    subjects.insert(aapl());
    subjects.insert(msft());
    let status = plan_rs_requests(&subjects, Some(&empty_config()), 1);
    match &status {
        RsRequestPlanningStatus::Ready(plan) => {
            assert_eq!(plan.subjects.len(), 2);
            assert_eq!(plan.unique_benchmarks.len(), 1);
            assert!(plan.unique_benchmarks.contains(&qqq()));
        }
        _ => panic!("expected Ready"),
    }
}

#[test]
fn required_securities_include_subjects_and_deduplicate_shared_benchmarks() {
    let cfg = config_with_overrides(vec![("US.AAPL", soxx()), ("US.MSFT", soxx())]);
    let subjects = [aapl(), msft()].into_iter().collect();
    let RsRequestPlanningStatus::Ready(plan) = plan_rs_requests(&subjects, Some(&cfg), 1) else {
        panic!("expected Ready")
    };
    assert_eq!(plan.required_securities, vec![aapl(), msft(), soxx()]);
}

#[test]
fn explicit_etf_benchmark_appears_in_plan() {
    let cfg = config_with_overrides(vec![("US.NVDA", soxx())]);
    let mut subjects = BTreeSet::new();
    subjects.insert(nvda());
    let status = plan_rs_requests(&subjects, Some(&cfg), 1);
    match &status {
        RsRequestPlanningStatus::Ready(plan) => {
            let entry = plan.subjects.get(&nvda()).unwrap();
            assert_eq!(entry.benchmark, soxx());
            assert_eq!(entry.source, BenchmarkSource::Explicit);
            assert!(plan.unique_benchmarks.contains(&soxx()));
        }
        _ => panic!("expected Ready"),
    }
}

#[test]
fn mixed_default_and_explicit() {
    let cfg = config_with_overrides(vec![("US.NVDA", igv())]);
    let mut subjects = BTreeSet::new();
    subjects.insert(aapl());
    subjects.insert(nvda());
    let status = plan_rs_requests(&subjects, Some(&cfg), 1);
    match &status {
        RsRequestPlanningStatus::Ready(plan) => {
            assert_eq!(plan.subjects.len(), 2);
            assert_eq!(plan.subjects.get(&aapl()).unwrap().benchmark, qqq());
            assert_eq!(plan.subjects.get(&nvda()).unwrap().benchmark, igv());
            assert_eq!(plan.unique_benchmarks.len(), 2);
            assert!(plan.unique_benchmarks.contains(&qqq()));
            assert!(plan.unique_benchmarks.contains(&igv()));
        }
        _ => panic!("expected Ready"),
    }
}

#[test]
fn deterministic_unique_benchmark_ordering() {
    let mut subjects = BTreeSet::new();
    subjects.insert(aapl());
    subjects.insert(msft());
    let plan1 = plan_rs_requests(&subjects, Some(&empty_config()), 1);
    let plan2 = plan_rs_requests(&subjects, Some(&empty_config()), 1);
    assert_eq!(plan1, plan2);
}

#[test]
fn config_generation_carried_to_plan() {
    let cfg = empty_config();
    let mut subjects = BTreeSet::new();
    subjects.insert(aapl());
    let status = plan_rs_requests(&subjects, Some(&cfg), 5);
    match &status {
        RsRequestPlanningStatus::Ready(plan) => {
            assert_eq!(plan.config_generation, cfg.config_generation);
            assert_eq!(plan.membership_version, cfg.membership_version);
            assert_eq!(plan.plan_generation, 5);
        }
        _ => panic!("expected Ready"),
    }
}
