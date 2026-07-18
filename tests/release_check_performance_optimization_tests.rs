//! Category: Governance + Performance.

use std::{fs, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn full_test_command_preserves_all_governance_coverage_without_duplicate_invocations() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(script.contains("FULL_TEST_COVERED_TARGETS"));
    assert!(script.contains("cargo\", \"test\", \"--all-targets\", \"--all-features\", \"--locked"));
    assert!(script.contains("standalone_duplicate_test_commands\": 0"));
    for target in [
        "runtime_performance_governance_tests",
        "performance_benchmark_governance_tests",
        "daemon_tui_boundary_governance_tests",
        "architecture_dependency_governance_tests",
        "architecture_refactoring_governance_tests",
        "architecture_modernization_roadmap_tests",
        "relative_strength_benchmark_modularization_tests",
        "security_governance_tests",
        "release_engineering_governance_tests",
        "operational_readiness_governance_tests",
    ] {
        assert!(script.contains(&format!("\"{target}\"")));
        assert!(
            !script.contains(&format!("\"--test\", \"{target}\"")),
            "duplicate standalone target {target}"
        );
    }
}

#[test]
fn release_build_and_performance_harness_reuse_one_release_artifact_set() {
    let release = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(release.contains("\"--bins\", \"--example\", \"performance_baseline\""));
    assert!(release.contains("\"--runs\", \"5\", \"--skip-build\""));
    let benchmark = fs::read_to_string(root().join("scripts/performance-benchmark.py")).unwrap();
    assert!(benchmark.contains("--skip-build"));
    assert!(benchmark.contains("prebuilt benchmark missing"));
    assert!(benchmark.contains("if skip_build:"));
    assert!(benchmark.contains("else:\n        build_release()"));
}

#[test]
fn missing_prebuilt_benchmark_is_detected() {
    let missing = std::env::temp_dir().join(format!(
        "moo-release-check-missing-benchmark-{}",
        std::process::id()
    ));
    let _ = fs::remove_file(&missing);
    let output = Command::new("python3")
        .args([
            "scripts/performance-benchmark.py",
            "check",
            "--runs",
            "5",
            "--skip-build",
        ])
        .current_dir(root())
        .env("MOO_PERFORMANCE_BENCHMARK_BINARY", &missing)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("prebuilt benchmark missing"));
}

#[test]
fn package_inventory_and_checksums_are_verified_by_the_orchestrator() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "def package_copy_map",
        "required release artifact missing",
        "def verify_package",
        "checksummed package artifact missing",
        "package checksum mismatch",
        "package inventory mismatch",
        "package_verified",
    ] {
        assert!(script.contains(marker), "missing package guard {marker}");
    }
}

#[test]
fn json_report_exposes_stage_timing_command_count_and_total_duration() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "\"timeline\"",
        "\"stage\": stage",
        "command_count",
        "total_duration_seconds",
        "duration_seconds",
        "binary_identity",
        "security_audit",
        "release_build",
        "checksum",
    ] {
        assert!(script.contains(marker), "missing timing evidence {marker}");
    }
}

#[test]
fn release_governance_documents_coverage_preserving_optimization() {
    let governance = fs::read_to_string(root().join("docs/release_governance.md")).unwrap();
    for marker in [
        "### Release-check execution efficiency",
        "not rerun as standalone Cargo commands",
        "one Cargo invocation",
        "uses `--skip-build` only after",
        "verifies every generated checksum",
        "A covered test is not skipped",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker {marker}"
        );
    }
}
