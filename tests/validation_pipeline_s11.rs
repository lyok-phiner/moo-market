//! 000S.11 — validation pipeline performance regression tooling contracts.
//!
//! These tests exercise scripts/validate.sh with mocked `cargo` and `git`
//! binaries on PATH. They never run the workspace suite.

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
    let dir = std::env::temp_dir().join(format!("moo-s11-{name}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_executable(path: &Path, content: &str) {
    fs::write(path, content).expect("write executable");
    let mut perms = fs::metadata(path).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).expect("chmod");
}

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
  diff) exit "${MOO_VALIDATE_TEST_DIFF_EXIT:-0}" ;;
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
    let timings = dir.join("timings.tsv");
    let _ = fs::remove_file(&log);
    let _ = fs::remove_file(&timings);
    let mut cmd = Command::new(repo_root().join("scripts/validate.sh"));
    cmd.args(args)
        .current_dir(repo_root())
        .env(
            "PATH",
            format!("{}:{}", dir.display(), std::env::var("PATH").unwrap()),
        )
        .env("MOO_VALIDATE_TEST_LOG", &log)
        .env("MOO_VALIDATION_TIMINGS_FILE", &timings)
        .env("MOO_TEST_TIMEOUT", "30");
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    cmd.output().expect("run validate.sh")
}

#[test]
fn full_fast_excludes_acceptance() {
    let dir = temp_dir("ff-no-acc");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full-fast"], &[]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !log_lines(&dir).iter().any(|l| l.contains("acceptance")),
        "full-fast must not run acceptance work"
    );
    let source = fs::read_to_string(repo_root().join("scripts/validation/validate.sh")).unwrap();
    assert!(!source.contains("acceptance.sh") || source.contains("run_acceptance"));
    assert!(
        source.contains("acceptance) run_acceptance"),
        "acceptance must be an explicit standalone mode"
    );
}

#[test]
fn full_does_not_duplicate_full_fast() {
    let dir = temp_dir("full-nodup");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full"], &[]);
    assert!(output.status.success());
    let lines = log_lines(&dir);
    assert_eq!(lines.iter().filter(|l| l.contains("CARGO fmt")).count(), 1);
    assert_eq!(lines.iter().filter(|l| l.contains("clippy")).count(), 1);
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("CARGO nextest run"))
            .count(),
        1
    );
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("CARGO test --doc"))
            .count(),
        1
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("fixture json integrity"),
        "full adds the fixture step"
    );
}

#[test]
fn acceptance_is_explicit() {
    let source = fs::read_to_string(repo_root().join("scripts/validation/validate.sh")).unwrap();
    assert!(source.contains("acceptance) run_acceptance"));
    assert!(!source.contains("full_fast) run_acceptance"));
    assert!(!source.contains("full) run_acceptance"));
    assert!(!source.contains("ci) run_acceptance"));
}

#[test]
fn timings_split_compile_and_execution() {
    let dir = temp_dir("timings");
    mock_bins(&dir);
    let timings = dir.join("timings.tsv");
    let output = run_validate(&dir, &["--full-fast"], &[]);
    assert!(output.status.success());
    let content = fs::read_to_string(&timings).expect("timings file generated");
    assert!(
        content.contains("cargo clippy"),
        "compile step timed: {content}"
    );
    assert!(
        content.contains("cargo nextest run"),
        "execution step timed: {content}"
    );
    assert!(content.contains("cargo test --doc"));
    for line in content.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 5, "label/start/end/elapsed/exit: {line}");
    }
}

#[test]
fn dry_run_prints_exact_commands() {
    let dir = temp_dir("dryrun");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full", "--dry-run"], &[]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("cargo clippy --all-targets --all-features"));
    assert!(stdout.contains("cargo nextest run"));
    assert!(stdout.contains("dry run: no commands executed"));
    assert!(
        log_lines(&dir).is_empty(),
        "dry run must not invoke cargo/git"
    );
}

#[test]
fn fingerprint_environment_is_stable() {
    let source = fs::read_to_string(repo_root().join("scripts/validation/validate.sh")).unwrap();
    // The scripts must never ASSIGN fingerprint-affecting variables; reads in
    // the plan output and the checkout guard are expected and harmless.
    for var in [
        "CARGO_TARGET_DIR",
        "RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTDOCFLAGS",
        "CARGO_BUILD_JOBS",
    ] {
        assert!(
            !source
                .lines()
                .any(|l| l.starts_with(&format!("{var}="))
                    || l.starts_with(&format!("export {var}="))),
            "must not assign {var}"
        );
    }
    assert!(!source.contains("--target-dir"));
    // --plan prints the fingerprint-affecting environment variables.
    let dir = temp_dir("fp");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--plan"], &[]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("CARGO_TARGET_DIR"));
    assert!(stdout.contains("RUSTFLAGS"));
}

#[test]
fn lifecycle_tests_use_prebuilt_binary() {
    let source = fs::read_to_string(
        repo_root().join("crates/moo-daemon-core/tests/daemon_lifecycle_command_s10.rs"),
    )
    .unwrap();
    assert!(source.contains("CARGO_BIN_EXE_moo-daemon"));
    assert!(!source.contains("cargo run"), "tests must not invoke cargo");
}

#[test]
fn default_full_does_not_invoke_cargo_run() {
    let source = fs::read_to_string(repo_root().join("scripts/validation/validate.sh")).unwrap();
    assert!(
        !source.contains("cargo run"),
        "default full must not invoke cargo run"
    );
    let start = fs::read_to_string(repo_root().join("scripts/start-daemon.sh")).unwrap();
    assert!(
        start.contains("cargo run"),
        "only the thin wrapper may use cargo run"
    );
}

#[test]
fn blocking_failure_stops_followup() {
    let dir = temp_dir("failfast");
    mock_bins(&dir);
    let output = run_validate(
        &dir,
        &["--full-fast"],
        &[("MOO_VALIDATE_TEST_FMT_EXIT", "7")],
    );
    assert_eq!(output.status.code(), Some(7));
    let cargo_calls = log_lines(&dir)
        .iter()
        .filter(|l| l.starts_with("CARGO"))
        .count();
    assert_eq!(
        cargo_calls, 1,
        "no expensive followup after a blocking failure"
    );
}

#[test]
fn slow_test_report_is_generated() {
    let dir = temp_dir("slowreport");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full-fast"], &[]);
    assert!(output.status.success());
    assert!(dir.join("timings.tsv").exists());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Slowest steps"),
        "summary must rank slowest steps"
    );
    // Preserve the timings file for the --timings read.
    let timings_path = dir.join("timings.tsv");
    let timings_content = fs::read_to_string(&timings_path).unwrap();
    let log = dir.join("invocations.log");
    let _ = fs::remove_file(&log);
    let timings_out = Command::new(repo_root().join("scripts/validate.sh"))
        .arg("--timings")
        .current_dir(repo_root())
        .env(
            "PATH",
            format!("{}:{}", dir.display(), std::env::var("PATH").unwrap()),
        )
        .env("MOO_VALIDATION_TIMINGS_FILE", &timings_path)
        .output()
        .expect("run --timings");
    let stdout = String::from_utf8_lossy(&timings_out.stdout);
    assert!(stdout.contains("elapsed"), "timings output: {stdout}");
    assert!(!timings_content.is_empty());
}

#[test]
fn validation_rejects_noncanonical_checkout() {
    let dir = temp_dir("guard-reject");
    mock_bins(&dir);
    // A redirected target directory is a non-canonical checkout signal.
    let output = run_validate(
        &dir,
        &["--full-fast"],
        &[("CARGO_TARGET_DIR", "/tmp/not-canonical-target")],
    );
    assert!(!output.status.success());
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        combined.contains("GUARD"),
        "guard must fail clearly: {combined}"
    );
    assert!(
        !log_lines(&dir).iter().any(|l| l.starts_with("CARGO")),
        "no cargo work may run when the guard rejects"
    );
}

#[test]
fn validation_accepts_canonical_checkout() {
    let dir = temp_dir("guard-accept");
    mock_bins(&dir);
    let output = run_validate(&dir, &["--full-fast"], &[]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("GUARD"));
    assert!(log_lines(&dir)
        .iter()
        .any(|l| l.contains("CARGO nextest run")));
}

#[test]
fn validation_does_not_create_worktree() {
    for script in [
        "scripts/validation/validate.sh",
        "scripts/validation/acceptance.sh",
    ] {
        let source = fs::read_to_string(repo_root().join(script)).unwrap();
        assert!(
            !source.contains("worktree add"),
            "{script} must not create worktrees"
        );
        assert!(
            !source.contains("git clone"),
            "{script} must not clone checkouts"
        );
    }
}

#[test]
fn canonical_target_directory_is_not_worktree_specific() {
    let source = fs::read_to_string(repo_root().join("scripts/validation/validate.sh")).unwrap();
    assert!(!source.contains("--target-dir"));
    assert!(
        !source.lines().any(|l| l.starts_with("CARGO_TARGET_DIR=")),
        "the script must not assign a worktree-specific target dir"
    );
    assert!(source.contains("target_dir=$(pwd -P)/target"));
}
