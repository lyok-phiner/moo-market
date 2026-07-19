//! Category: Governance + Performance.

use std::{collections::BTreeMap, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry() -> toml::Value {
    toml::from_str(&fs::read_to_string(root().join("docs/release_cache_registry.toml")).unwrap())
        .unwrap()
}

#[test]
fn cache_registry_declares_profiles_validity_and_invalidation() {
    let registry = registry();
    assert_eq!(
        registry["freshness_authority"].as_str(),
        Some("Cargo fingerprints")
    );
    assert_eq!(
        registry["command_results_cached_as_pass"].as_bool(),
        Some(false)
    );
    assert_eq!(registry["artifact_copying_allowed"].as_bool(), Some(false));
    let profiles = registry["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 3);
    for expected in ["developer", "test", "release"] {
        let profile = profiles
            .iter()
            .find(|profile| profile["name"].as_str() == Some(expected))
            .unwrap();
        for field in [
            "producer_commands",
            "artifact_root",
            "consumers",
            "validity",
            "invalidation",
            "stale_policy",
        ] {
            assert!(profile.get(field).is_some(), "{expected} missing {field}");
        }
    }
}

#[test]
fn every_artifact_has_one_producer_and_declared_consumers() {
    let registry = registry();
    let mut producers = BTreeMap::new();
    for artifact in registry["artifacts"].as_array().unwrap() {
        let name = artifact["name"].as_str().unwrap();
        assert!(producers
            .insert(name, artifact["producer"].as_str().unwrap())
            .is_none());
        assert!(!artifact["consumers"].as_array().unwrap().is_empty());
    }
    assert_eq!(producers["moo-daemon"], "release_build");
    assert_eq!(producers["moo-tui"], "release_build");
    assert_eq!(producers["performance_baseline"], "release_build");
    assert_eq!(producers["release_package"], "package");
}

#[test]
fn release_build_records_cargo_verbose_freshness_evidence() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "cargo_cache_evidence: bool = False",
        "line.startswith(\"Fresh \")",
        "line.startswith(\"Compiling \")",
        "line.startswith(\"Dirty \")",
        "\"classification\": \"warm_unchanged\" if compiling_units == 0 else \"rebuilt_units\"",
        "\"command_result_cached_as_pass\": False",
        "\"cargo_cache_evidence\": True",
        "report[\"release_cache_evidence\"]",
    ] {
        assert!(
            script.contains(marker),
            "missing cache evidence marker: {marker}"
        );
    }
    assert!(script.contains("\"--locked\", \"-v\""));
}

#[test]
fn stale_release_artifacts_still_fail_identity_and_package_guards() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    let pipeline = fs::read_to_string(root().join("docs/release_pipeline_registry.toml")).unwrap();
    for marker in [
        "validate_version_lines(lines, version, commit, target)",
        "verify_package(package)",
        "package_verified",
        "embedded commit equals HEAD",
        "identity validation rejects stale commit metadata",
        "destination package directory is replaced before assembly",
        "verify_package recomputes every digest",
    ] {
        assert!(
            script.contains(marker) || pipeline.contains(marker),
            "missing stale guard: {marker}"
        );
    }
}

#[test]
fn cache_governance_preserves_workspace_and_release_guarantees() {
    let governance = fs::read_to_string(root().join("docs/release_cache_governance.md")).unwrap();
    for marker in [
        "Cargo fingerprints are the only authority",
        "never caches a command result as a pass",
        "Test and release profile products are not interchangeable",
        "CARGO_INCREMENTAL=0",
        "No worktree, copied repository, or target override",
        "identity probes require version, commit, rustc, and target",
        "SHA-256 digests are recomputed",
        "cargo clean",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker: {marker}"
        );
    }
}

#[test]
fn required_measurements_and_release_inventory_are_registered() {
    let registry = fs::read_to_string(root().join("docs/release_cache_registry.toml")).unwrap();
    for measurement in [
        "cold build",
        "same-workspace warm build",
        "changed-source build",
        "unchanged-source build",
    ] {
        assert!(registry.contains(measurement));
    }
    let manifest = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    assert!(manifest.contains("docs/release_cache_governance.md"));
    assert!(manifest.contains("docs/release_cache_registry.toml"));
    assert!(manifest.contains("release_cache_artifact_reuse_tests"));
}
