//! 000S.9 — validation pipeline mode contracts.
//!
//! These tests exercise scripts/validate.sh with mocked `cargo` and `git`
//! binaries on PATH. They never recursively run the workspace suite.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("moo-s9-{name}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_executable(path: &Path, content: &str) {
    fs::write(path, content).expect("write executable");
    let mut perms = fs::metadata(path).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).expect("chmod");
}

/// Returns a directory containing mocked cargo/git that log invocations to
/// $MOO_VALIDATE_TEST_LOG and fail per environment override.
fn mock_bins(dir: &Path) {
    write_executable(
        &dir.join("cargo"),
        r#"#!/usr/bin/env bash
echo "CARGO $*" >> "${MOO_VALIDATE_TEST_LOG:?}"
case "$1" in
  clippy) exit "${MOO_VALIDATE_TEST_CLIPPY_EXIT:-0}" ;;
  fmt) exit "${MOO_VALIDATE_TEST_FMT_EXIT:-0}" ;;
  nextest) exit "${MOO_VALIDATE_TEST_NEXTEST_EXIT:-0}" ;;
  check) exit "${MOO_VALIDATE_TEST_CHECK_EXIT:-0}" ;;
  test) exit "${MOO_VALIDATE_TEST_TEST_EXIT:-0}" ;;
esac
exit 0
"#,
    );
    write_executable(
        &dir.join("git"),
        r#"#!/usr/bin/env bash
echo "GIT $*" >> "${MOO_VALIDATE_TEST_LOG:?}"
case "$1" in
  rev-parse) echo "/home/phiner/projects/moo/code" ;;
  worktree) echo "worktree /home/phiner/projects/moo/code" ;;
esac
exit 0
"#,
    );
}

fn log_lines(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join("invocations.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn run_validate(dir: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> std::process::Output {
    let log = dir.join("invocations.log");
    let _ = fs::remove_file(&log);
    let mut cmd = Command::new(repo_root().join("scripts/validate.sh"));
    cmd.args(args)
        .current_dir(repo_root())
        .env(
            "PATH",
            format!("{}:{}", dir.display(), std::env::var("PATH").unwrap()),
        )
        .env("MOO_VALIDATE_TEST_LOG", &log);
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    cmd.output().expect("run validate.sh")
}

#[test]
fn focused_mode_runs_only_selected_scope() {
    let dir = temp_dir("focused");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--focused", "resident_session_cache"], &[]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines = log_lines(&dir);
    assert!(lines.iter().any(|l| l.contains("CARGO fmt --all --check")));
    assert!(lines.iter().any(|l| l == "CARGO check"));
    assert!(lines.iter().any(|l| l.contains(
        "nextest run --test resident_session_cache_s4 --test resident_session_cache_live_fanout_s6"
    )));
    assert!(
        !lines.iter().any(|l| l.contains("clippy")),
        "focused mode must not run workspace-wide clippy"
    );
    assert!(
        !lines.iter().any(|l| l.contains("CARGO test --doc")),
        "focused mode must not run doctests"
    );
}

#[test]
fn full_mode_covers_all_required_guarantees_once() {
    let dir = temp_dir("full");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full"], &[]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines = log_lines(&dir);
    let fmt = lines
        .iter()
        .filter(|l| l.contains("CARGO fmt --all --check"))
        .count();
    let clippy = lines
        .iter()
        .filter(|l| l.contains("clippy --all-targets --all-features -- -D warnings"))
        .count();
    let nextest = lines
        .iter()
        .filter(|l| l.contains("CARGO nextest run"))
        .count();
    let doc = lines
        .iter()
        .filter(|l| l.contains("CARGO test --doc"))
        .count();
    let diff = lines
        .iter()
        .filter(|l| l.contains("GIT diff --check"))
        .count();
    assert_eq!(fmt, 1);
    assert_eq!(clippy, 1);
    assert_eq!(nextest, 1);
    assert_eq!(doc, 1);
    assert_eq!(diff, 1);
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("CARGO test -q") || l.contains("CARGO test --all-targets")),
        "full mode must not run a second complete test execution"
    );
}

#[test]
fn ci_mode_returns_original_failure_status() {
    let dir = temp_dir("ci");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--ci"], &[("MOO_VALIDATE_TEST_CLIPPY_EXIT", "66")]);
    assert_eq!(output.status.code(), Some(66));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("VALIDATE_RESULT\tFAIL\t66"));
    assert!(stdout.contains("VALIDATE_STEP\tfail\tcargo clippy"));
    assert!(stdout.contains("VALIDATE_STEP\tpass\tcargo nextest run"));
    // CI continues to collect the failure matrix while preserving the first
    // original failing exit status.
    assert!(log_lines(&dir)
        .iter()
        .any(|l| l.contains("CARGO test --doc")));
}

#[test]
fn blocking_failure_stops_expensive_followup() {
    let dir = temp_dir("failfast");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full"], &[("MOO_VALIDATE_TEST_FMT_EXIT", "7")]);
    assert_eq!(output.status.code(), Some(7));
    let lines = log_lines(&dir);
    let cargo_lines: Vec<_> = lines.iter().filter(|l| l.starts_with("CARGO")).collect();
    assert_eq!(
        cargo_lines.len(),
        1,
        "no expensive followup after a blocking failure"
    );
    assert!(cargo_lines[0].contains("CARGO fmt --all --check"));
}

#[test]
fn canonical_target_directory_is_reused() {
    // No governed validation script may override CARGO_TARGET_DIR or pass
    // --target-dir; the canonical repository target/ is inherited.
    for script in [
        "scripts/validation/validate.sh",
        "scripts/validate-full.sh",
        "scripts/validate-fast.sh",
        "scripts/validate-phase.sh",
    ] {
        let source = fs::read_to_string(repo_root().join(script)).unwrap();
        assert!(
            !source.lines().any(|l| l.starts_with("CARGO_TARGET_DIR="))
                && !source.contains("--target-dir"),
            "{script} must not override the canonical target directory"
        );
    }
    // Behavioral: the script inherits the caller's CARGO_TARGET_DIR unchanged.
    let dir = temp_dir("targetdir");
    mock_bins(&dir);
    let output = run_validate(
        &dir,
        &["--focused", "--test=resident_session_cache_s4"],
        &[("CARGO_TARGET_DIR", "/canonical/reuse/check")],
    );
    assert!(output.status.success());
    assert!(log_lines(&dir).iter().any(|l| l.contains("CARGO check")));
}

#[test]
fn full_mode_does_not_duplicate_complete_test_execution() {
    let dir = temp_dir("nodup");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full"], &[]);
    assert!(output.status.success());
    let lines = log_lines(&dir);
    let nextest_runs = lines
        .iter()
        .filter(|l| l.contains("CARGO nextest run"))
        .count();
    let legacy_full_test_runs = lines
        .iter()
        .filter(|l| l.contains("CARGO test --all-targets") || l.contains("CARGO test -q"))
        .count();
    assert_eq!(nextest_runs, 1);
    assert_eq!(legacy_full_test_runs, 0);
}

#[test]
fn governance_checks_remain_enabled() {
    // The full mode runs cargo-nextest without target filters or exclusions,
    // so every registered governance target executes in the full test run.
    let source = fs::read_to_string(repo_root().join("scripts/validation/validate.sh")).unwrap();
    assert!(source.contains("cargo nextest run"));
    assert!(!source.contains("nextest run --test"));
    // Governance targets exist and stay registered in the category registry.
    let registry =
        fs::read_to_string(repo_root().join("tests/test_category_registry.toml")).unwrap();
    for target in [
        "ipc_contract_governance_tests",
        "architecture_refactoring_governance_tests",
        "domain_model_governance_tests",
    ] {
        assert!(registry.contains(&format!("{target}.rs")));
    }
    let dir = temp_dir("governance");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--focused", "ipc_governance"], &[]);
    assert!(output.status.success());
    assert!(log_lines(&dir)
        .iter()
        .any(|l| l.contains("nextest run --test ipc_contract_governance_tests")));
}

#[test]
fn unknown_scope_fails_clearly() {
    let dir = temp_dir("unknown");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--focused", "zzz_unknown_scope_xyz"], &[]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown validation scope"),
        "stderr={stderr}"
    );
    assert!(
        log_lines(&dir).is_empty(),
        "scope resolution must fail before any cargo invocation"
    );
}
