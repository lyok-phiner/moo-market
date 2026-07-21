//! Category: Governance + Performance.

use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry() -> toml::Value {
    toml::from_str(&fs::read_to_string(root().join("docs/validation_tier_registry.toml")).unwrap())
        .unwrap()
}

#[test]
fn validation_tier_registry_declares_exact_purposes_and_progression() {
    let registry = registry();
    let tiers = registry["tiers"].as_array().unwrap();
    assert_eq!(tiers.len(), 3);
    let by_name: BTreeMap<_, _> = tiers
        .iter()
        .map(|tier| (tier["name"].as_str().unwrap(), tier))
        .collect();
    assert_eq!(
        by_name.keys().copied().collect::<Vec<_>>(),
        ["developer", "pre-merge", "release"]
    );
    for name in ["developer", "pre-merge", "release"] {
        let tier = by_name[name];
        assert!(!tier["purpose"].as_str().unwrap().is_empty());
        assert!(!tier["command"].as_str().unwrap().is_empty());
        assert!(!tier["next_action_on_success"].as_str().unwrap().is_empty());
        assert!(!tier["next_action_on_failure"].as_str().unwrap().is_empty());
        assert_eq!(tier["all_targets"].as_bool(), Some(true));
        assert_eq!(tier["all_features"].as_bool(), Some(true));
        assert_eq!(tier["locked"].as_bool(), Some(true));
        assert_eq!(tier["warnings_denied"].as_bool(), Some(true));
    }
}

#[test]
fn profile_boundaries_are_monotonic_and_behavior_identical() {
    let registry = registry();
    let tiers = registry["tiers"].as_array().unwrap();
    let stages = |index: usize| {
        tiers[index]["stages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|stage| stage.as_str().unwrap())
            .collect::<Vec<_>>()
    };
    let developer = stages(0);
    let pre_merge = stages(1);
    let release = stages(2);
    assert_eq!(developer, ["format", "check", "clippy"]);
    assert_eq!(&pre_merge[..developer.len()], developer);
    assert_eq!(&release[..pre_merge.len()], pre_merge);
    assert_eq!(tiers[0]["full_tests"].as_bool(), Some(false));
    assert_eq!(tiers[1]["full_tests"].as_bool(), Some(true));
    assert_eq!(tiers[2]["full_tests"].as_bool(), Some(true));
    assert!(registry["behavior_policy"]
        .as_str()
        .unwrap()
        .contains("do not select product features"));
}

#[test]
fn release_only_gates_and_package_are_protected() {
    let registry = registry();
    let tiers = registry["tiers"].as_array().unwrap();
    for tier in &tiers[..2] {
        assert_eq!(tier["release_artifacts"].as_bool(), Some(false));
        assert_eq!(tier["package_allowed"].as_bool(), Some(false));
        assert_eq!(tier["release_eligible"].as_bool(), Some(false));
    }
    assert_eq!(tiers[2]["release_artifacts"].as_bool(), Some(true));
    assert_eq!(tiers[2]["package_allowed"].as_bool(), Some(true));
    assert_eq!(tiers[2]["release_eligible"].as_bool(), Some(true));

    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(script.contains("package assembly requires --validation-profile release"));
    assert!(script.contains("default=\"release\""));
}

#[test]
fn command_dependencies_and_failure_next_actions_are_explicit() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "\"cargo_invocation_graph\"",
        "\"purpose\"",
        "\"release_eligible\"",
        "validation stage {stage!r} failed for profile {profile!r}",
        "next action: {next_actions[profile]}",
        "developer success is insufficient",
        "rerun the complete release tier from a clean worktree",
    ] {
        assert!(
            script.contains(marker),
            "missing workflow evidence {marker}"
        );
    }
}

#[test]
fn developer_entrypoint_declares_purpose_and_rejects_unknown_tiers() {
    let launcher = root().join("scripts/developer-validation.sh");
    let source = fs::read_to_string(&launcher).unwrap();
    for marker in [
        "tier=$TIER purpose=$PURPOSE",
        "next_action=$NEXT_ACTION",
        "developer, pre-merge, or release",
        "--validation-profile \"$TIER\"",
        "PROFILE_ARGS+=(--allow-dirty)",
    ] {
        assert!(source.contains(marker), "launcher missing {marker}");
    }
    let output = Command::new(&launcher)
        .arg("unknown")
        .current_dir(root())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown tier 'unknown'"));
}

#[test]
fn validation_target_taxonomy_preserves_full_coverage_and_entrypoints() {
    let taxonomy = fs::read_to_string(root().join("docs/validation_target_taxonomy.toml")).unwrap();
    for marker in [
        "full_validation_policy",
        "release_policy",
        "name = \"core\"",
        "name = \"governance\"",
        "name = \"live_probe\"",
        "name = \"benchmark\"",
        "full = true",
        "release = true",
        "incremental_experiment",
    ] {
        assert!(taxonomy.contains(marker), "taxonomy missing {marker}");
    }
    for script in [
        "validate-fast.sh",
        "validate-phase.sh",
        "validate-full.sh",
        "profile-validation.sh",
        "profile-incremental.sh",
    ] {
        assert!(
            root().join("scripts").join(script).is_file(),
            "missing {script}"
        );
    }
}

#[test]
fn documentation_prevents_tier_and_ide_misuse() {
    let docs = fs::read_to_string(root().join("docs/developer_validation_workflow.md")).unwrap();
    for marker in [
        "Developer — local coding iteration",
        "Pre-Merge — integration confidence",
        "Release — production artifact assurance",
        "Developer success is not merge or release evidence",
        "Only release success is release evidence",
        "Failures are never converted to success",
        "IDE diagnostics are advisory feedback only",
        "do not replace the declared tier command",
        "Do not set a different `CARGO_TARGET_DIR`",
    ] {
        assert!(
            docs.contains(marker),
            "workflow documentation missing {marker}"
        );
    }
}
