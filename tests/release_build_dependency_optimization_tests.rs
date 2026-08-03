//! Category: Governance + Performance.

use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn production_toml_keeps_parse_and_drops_display() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains(
        "toml = { version = \"0.8\", default-features = false, features = [\"parse\"] }"
    ));
    assert!(!cargo.contains("toml = \"0.8\""));

    let production = fs::read_to_string(root().join("src/config/app_config.rs")).unwrap();
    assert!(production.contains("toml::from_str"));
    assert!(!production.contains("toml::to_"));
}

#[test]
fn committed_generated_protos_replace_release_time_codegen() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(!cargo.contains("prost-build"));
    let build = fs::read_to_string(root().join("build.rs")).unwrap();
    assert!(build.contains("copy_generated_protos"));
    assert!(build.contains("PathBuf::from(\"generated\")"));
    assert!(build.contains("fs::copy(&path, destination)"));
    assert!(!build.contains("compile_protos"));
    for file in [
        "generated_protos.rs",
        "common.rs",
        "qot_common.rs",
        "qot_request_history_kl.rs",
    ] {
        assert!(root().join("generated").join(file).is_file());
    }
}

#[test]
fn removed_build_only_packages_are_absent_from_lockfile() {
    let lock = fs::read_to_string(root().join("Cargo.lock")).unwrap();
    for removed in [
        "prost-build",
        "prost-types",
        "prettyplease",
        "petgraph",
        "multimap",
        "regex 1.12.4",
        "toml_write",
        "itertools 0.14.0",
    ] {
        assert!(
            !lock.contains(removed),
            "removed build cost remains: {removed}"
        );
    }
    for retained in ["prost", "toml_edit", "regex-automata", "ratatui", "tokio"] {
        assert!(
            lock.contains(retained),
            "required dependency missing: {retained}"
        );
    }
}

#[test]
fn required_runtime_features_and_release_artifacts_are_unchanged() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    for feature in [
        "net",
        "io-util",
        "time",
        "macros",
        "rt-multi-thread",
        "sync",
        "signal",
        "env-filter",
    ] {
        assert!(
            cargo.contains(feature),
            "required runtime feature missing: {feature}"
        );
    }
    assert!(!cargo.contains("[profile.release]"));

    let manifest = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    for binary in ["moo-daemon", "moo-tui"] {
        assert!(manifest.contains(&format!("name = \"{binary}\"")));
    }
    assert!(manifest.contains("cargo build --release --workspace --bins --locked"));
}

#[test]
fn dependency_owners_and_feature_rationale_are_registered() {
    let registry =
        fs::read_to_string(root().join("docs/architecture_dependency_registry.toml")).unwrap();
    assert!(registry.contains(
        "configuration parsing; serialization/display features are intentionally disabled"
    ));
    assert!(registry
        .contains("committed prost-generated official protobuf representation copied to OUT_DIR"));

    let governance = fs::read_to_string(root().join("docs/release_governance.md")).unwrap();
    for marker in [
        "Release build dependency feature policy",
        "clean-target timing distributions",
        "smaller than observed machine variance",
        "full regression",
        "rollback plan",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker: {marker}"
        );
    }
}

#[test]
fn release_pipeline_keeps_fresh_build_identity_and_checksum_guards() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "cargo\", \"build\", \"--release\", \"--workspace\", \"--bins\", \"--example\", \"performance_baseline\", \"--locked",
        "validate_version_lines(lines, version, commit, target)",
        "verify_package(package)",
        "package_verified",
    ] {
        assert!(script.contains(marker), "missing release guard: {marker}");
    }
}
