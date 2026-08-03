//! Category: Governance + Performance.

use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn release_core_overlaps_test_and_release_profiles_after_strict_lint() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(script.contains("run_parallel(release_tasks, report, group=\"release_core\")"));
    assert!(script.contains("\"stage\": \"tests\""));
    assert!(script.contains("\"stage\": \"release_build\""));
    assert!(script.contains("\"depends_on\": [\"clippy\"]"));
    assert!(
        script.contains("\"cargo\", \"test\", \"--all-targets\", \"--all-features\", \"--locked\"")
    );
    assert!(script.contains("\"cargo\", \"build\", \"--release\", \"--workspace\", \"--bins\", \"--example\", \"performance_baseline\", \"--locked\""));
}

#[test]
fn developer_and_premerge_boundaries_remain_unchanged() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(script.contains("if args.validation_profile == \"developer\""));
    assert!(script.contains("if args.validation_profile == \"pre-merge\""));
    assert_eq!(script.matches("stage=\"tests\"").count(), 1);
    let registry = fs::read_to_string(root().join("docs/validation_tier_registry.toml")).unwrap();
    assert!(registry.contains("stages = [\"format\", \"check\", \"clippy\"]"));
    assert!(registry.contains("stages = [\"format\", \"check\", \"clippy\", \"tests\"]"));
}

#[test]
fn release_artifacts_identity_and_package_guards_are_unchanged() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "--release\", \"--workspace\", \"--bins\", \"--example\", \"performance_baseline",
        "validate_version_lines(lines, version, commit, target)",
        "current release build exited zero",
        "verify_package(package)",
        "package_verified",
    ] {
        assert!(
            script.contains(marker)
                || fs::read_to_string(root().join("docs/release_pipeline_registry.toml"))
                    .unwrap()
                    .contains(marker),
            "missing artifact protection {marker}"
        );
    }
}

#[test]
fn optimization_profile_features_and_binary_inventory_are_not_weakened() {
    let manifest = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(!manifest.contains("[profile.release]"));
    let release_manifest = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    for binary in ["moo-daemon", "moo-tui"] {
        assert!(release_manifest.contains(&format!("name = \"{binary}\"")));
    }
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(script.contains("--all-features"));
    assert!(!script.contains("--no-default-features"));
    assert!(!script.contains("CARGO_PROFILE_RELEASE_OPT_LEVEL"));
}

#[test]
fn critical_path_registry_and_governance_document_profile_isolation() {
    let registry = fs::read_to_string(root().join("docs/release_pipeline_registry.toml")).unwrap();
    let governance = fs::read_to_string(root().join("docs/release_governance.md")).unwrap();
    for marker in [
        "cargo_test_profile",
        "cargo_release_profile",
        "parallel_group = \"release_core\"",
        "same-profile Cargo producers remain serial",
    ] {
        assert!(
            registry.contains(marker),
            "missing registry evidence {marker}"
        );
    }
    for marker in [
        "full test-profile regression",
        "release-profile artifact build",
        "distinct Cargo profile directories",
        "same-profile Cargo producers remain serial",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance evidence {marker}"
        );
    }
}

#[test]
fn build_timing_evidence_keeps_build_script_and_dependency_analysis_visible() {
    let governance = fs::read_to_string(root().join("docs/release_governance.md")).unwrap();
    assert!(governance.contains("Cargo timing"));
    assert!(governance.contains("build.rs"));
    assert!(governance.contains("prost-build"));
    assert!(governance.contains("ratatui"));
    assert!(governance.contains("tokio"));
}
