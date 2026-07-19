//! Category: Governance + Performance.

use std::{fs, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn policy_requires_main_checkout_and_prohibits_isolated_agent_workspaces() {
    let policy = fs::read_to_string(root().join("docs/agent_workspace_policy.md")).unwrap();
    for marker in [
        "main repository checkout",
        "linked `git worktree`",
        "clone or copy the repository",
        "`CARGO_TARGET_DIR`",
        "`--target-dir`",
        "command result into a pass",
    ] {
        assert!(policy.contains(marker), "missing policy marker: {marker}");
    }

    let agents = fs::read_to_string(root().join("AGENTS.md")).unwrap();
    assert!(agents.contains("Agent Workspace and Build Cache Policy"));
    assert!(agents.contains("Do not create or use linked Git worktrees"));
}

#[test]
fn executable_registry_declares_cache_validity_and_evidence() {
    let registry = fs::read_to_string(root().join("docs/agent_workspace_registry.toml")).unwrap();
    for marker in [
        "required_type = \"main_checkout\"",
        "linked_worktree_allowed = false",
        "environment_override = \"forbidden\"",
        "required_same_toolchain = true",
        "required_same_target = true",
        "required_same_features = true",
        "required_same_lockfile = true",
        "fingerprint_authority = \"Cargo\"",
        "command_results_cached_as_pass = false",
        "phase_report_required = true",
    ] {
        assert!(
            registry.contains(marker),
            "missing registry marker: {marker}"
        );
    }
}

#[test]
fn validation_enforces_workspace_and_target_before_commands() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "workspace_policy_evidence(args, target)",
        "--show-toplevel",
        "--git-common-dir",
        "agent workspace policy forbids linked git worktrees",
        "agent workspace policy forbids CARGO_TARGET_DIR",
        "cargo\", \"metadata\", \"--no-deps\", \"--locked",
        "target_directory != GOVERNED_TARGET_DIR.resolve()",
        "\"workspace_policy\"",
        "\"command_results_cached_as_pass\": False",
    ] {
        assert!(
            script.contains(marker),
            "missing enforcement marker: {marker}"
        );
    }
    let evidence_position = script
        .find("workspace_policy_evidence(args, target)")
        .unwrap();
    let format_position = script
        .find("run([\"cargo\", \"fmt\", \"--check\"]")
        .unwrap();
    assert!(evidence_position < format_position);
}

#[test]
fn current_checkout_and_cargo_target_match_governed_paths() {
    let root = root().canonicalize().unwrap();
    let git_root = command_output(&["git", "rev-parse", "--show-toplevel"]);
    assert_eq!(PathBuf::from(git_root).canonicalize().unwrap(), root);
    let git_dir = command_output(&["git", "rev-parse", "--git-dir"]);
    let common_dir = command_output(&["git", "rev-parse", "--git-common-dir"]);
    assert_eq!(git_dir, common_dir);

    let metadata = command_output(&[
        "cargo",
        "metadata",
        "--no-deps",
        "--locked",
        "--format-version",
        "1",
    ]);
    assert!(metadata.contains(&format!("\"workspace_root\":\"{}\"", root.display())));
    assert!(metadata.contains(&format!(
        "\"target_directory\":\"{}\"",
        root.join("target").display()
    )));
}

#[test]
fn phase_template_requires_workspace_and_cache_reporting() {
    let template = fs::read_to_string(root().join("docs/phase-template.md")).unwrap();
    for marker in [
        "Agent Workspace and Build Cache Impact",
        "Execution workspace path and type",
        "Linked worktree used",
        "Cargo target path and reuse status",
        "Toolchain/target/features/lockfile/profile consistency",
        "Command results executed rather than cached as passes",
    ] {
        assert!(template.contains(marker), "missing report marker: {marker}");
    }
}

#[test]
fn developer_workflow_preserves_repository_target_and_fingerprint_semantics() {
    let workflow =
        fs::read_to_string(root().join("docs/developer_validation_workflow.md")).unwrap();
    for marker in [
        "main repository checkout",
        "verifies the Git root, main-worktree identity, Cargo workspace root",
        "Cargo fingerprints",
        "Every command still executes",
        "cannot serve as phase completion or release evidence",
    ] {
        assert!(
            workflow.contains(marker),
            "missing workflow marker: {marker}"
        );
    }
}

fn command_output(arguments: &[&str]) -> String {
    let output = Command::new(arguments[0])
        .args(&arguments[1..])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}
