mod support;

use std::fs;
use support::aos_kernel::{load_aos_kernel, repo_root, validate_aos_kernel};

#[test]
fn global_acceptance_manifest_is_explicit_and_same_state_bound() {
    let root = repo_root();
    let text = fs::read_to_string(root.join("design/aos/acceptance.toml")).unwrap();
    assert!(text.contains("phase = \"000A.8\""));
    assert!(text.contains("same_state_required = true"));
    for command in [
        "cargo fmt --all --check",
        "cargo check --all-targets --all-features",
        "cargo clippy --all-targets --all-features -- -D warnings",
        "cargo test --all-targets --all-features",
        "git diff --check",
    ] {
        assert!(
            text.contains(command),
            "missing acceptance command: {command}"
        );
    }
}

#[test]
fn global_acceptance_statuses_use_only_allowed_values() {
    let root = repo_root();
    let text = fs::read_to_string(root.join("design/aos/acceptance.toml")).unwrap();
    assert!(text.contains("status = \"PASS\""));
    assert!(!text.contains("PARTIAL"));
    assert!(text.contains("global.kernel-schema"));
    assert!(text.contains("global.worktree-safety"));
}

#[test]
fn global_acceptance_reflects_final_repository_acceptance() {
    let root = repo_root();
    let text = fs::read_to_string(root.join("design/aos/acceptance.toml")).unwrap();
    assert!(text.contains("global.repository-governance"));
    assert!(text.contains("global.full-validation"));
    assert!(text.contains("plugin.timeline"));
    assert!(text.contains("status = \"accepted\""));
}

#[test]
fn global_kernel_still_validates_with_acceptance_manifest_declared() {
    let root = repo_root();
    let kernel = load_aos_kernel(&root).unwrap();
    assert!(kernel
        .manifest
        .files
        .acceptance
        .ends_with("acceptance.toml"));
    assert!(validate_aos_kernel(&root, &kernel).is_empty());
}
