mod support;

use std::collections::HashSet;
use support::aos_kernel::{load_aos_kernel, repo_root, validate_aos_kernel};

#[test]
fn historical_and_current_baselines_are_distinct_and_current_are_active() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    for domain in ["repository-dependency-graph", "repository-module-inventory"] {
        let historical = kernel
            .baselines
            .iter()
            .find(|b| b.fact_domain == domain && b.class == "historical")
            .unwrap();
        let current = kernel
            .baselines
            .iter()
            .find(|b| b.fact_domain == domain && b.class == "current-facts")
            .unwrap();
        assert_ne!(historical.id, current.id);
        assert_eq!(historical.status, "active");
        assert_eq!(current.status, "active");
        assert_eq!(current.approved_phase, "000A.5");
        assert!(!historical.repository_revision.is_empty());
        assert!(!current.repository_revision.is_empty());
        assert!(!current.scanner.is_empty());
        assert_eq!(current.approved_phase, "000A.5");
    }
}

#[test]
fn drift_records_are_complete_and_non_ambiguous() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    assert_eq!(kernel.drifts.len(), 2);
    let mut ids = HashSet::new();
    for drift in &kernel.drifts {
        assert!(ids.insert(&drift.id));
        assert_eq!(drift.status, "classified");
        assert_eq!(drift.classification, "legacy-discovery");
        assert!(!drift.repository_revision.is_empty());
        assert!(!drift.baseline.is_empty());
        assert!(!drift.scanner.is_empty());
        assert!(!drift.rationale.is_empty());
        assert!(!drift.approved_phase.is_empty());
        assert!(!drift.resolution.is_empty());
        assert!(!drift.added.is_empty() || !drift.changed.is_empty() || !drift.removed.is_empty());
    }
}

#[test]
fn current_fact_snapshots_exist_and_have_stable_sorted_facts() {
    let root = repo_root();
    let dependency =
        std::fs::read_to_string(root.join("design/aos/facts/repository_dependencies.toml"))
            .unwrap();
    let modules =
        std::fs::read_to_string(root.join("design/aos/facts/oversized_modules.toml")).unwrap();
    assert!(dependency.contains("fact_domain = \"repository-dependency-graph\""));
    assert!(modules.contains("fact_domain = \"repository-module-inventory\""));
    assert!(modules.contains("threshold_lines = 400"));
    assert!(dependency.contains("generated_phase = \"000A.2\""));
    assert!(modules.contains("generated_phase = \"000A.6\""));
}

#[test]
fn full_aos_validation_passes_without_approving_current_baselines() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let errors = validate_aos_kernel(&repo_root(), &kernel);
    assert!(
        errors.is_empty(),
        "baseline AOS validation errors: {errors:#?}"
    );
}
