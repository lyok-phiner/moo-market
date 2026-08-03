//! Category: Governance + Performance.

use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn tracing_subscriber_enables_only_required_runtime_features() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains(
        "tracing-subscriber = { version = \"0.3\", default-features = false, features = [\"env-filter\", \"fmt\"] }"
    ));
    let support =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon/support.rs"))
            .unwrap();
    assert!(support.contains("EnvFilter::try_new(log_level)"));
    assert!(support.contains("tracing_subscriber::fmt::layer().with_ansi(false)"));
    assert!(support.contains("MooError::InvalidConfig"));
}

#[test]
fn removed_logging_transitives_are_absent_from_lockfile() {
    let lock = fs::read_to_string(root().join("Cargo.lock")).unwrap();
    for removed in ["nu-ansi-term", "tracing-log", "valuable"] {
        assert!(
            !lock.contains(removed),
            "removed package remains: {removed}"
        );
    }
    for retained in [
        "tracing-subscriber",
        "regex-automata",
        "ratatui",
        "crossterm",
        "tokio",
    ] {
        assert!(
            lock.contains(retained),
            "required package missing: {retained}"
        );
    }
}

#[test]
fn required_tui_tokio_and_logging_capabilities_are_preserved() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("ratatui = { version = \"0.30\""));
    assert!(cargo.contains("crossterm = \"0.28\""));
    for feature in [
        "net",
        "io-util",
        "time",
        "macros",
        "rt-multi-thread",
        "sync",
        "signal",
    ] {
        assert!(
            cargo.contains(feature),
            "Tokio capability missing: {feature}"
        );
    }
    let theme = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/theme.rs")).unwrap();
    assert!(theme.contains(".underline_color(self.positive)"));
    assert!(theme.contains(".underline_color(self.negative)"));
}

#[test]
fn compilation_registry_ranks_contributors_and_justifies_every_review() {
    let registry =
        fs::read_to_string(root().join("docs/release_dependency_compilation_registry.toml"))
            .unwrap();
    for marker in [
        "name = \"moo library\"",
        "name = \"moo-daemon\"",
        "name = \"toml_edit\"",
        "name = \"ratatui\"",
        "name = \"regex-automata\"",
        "name = \"tokio\"",
        "name = \"tracing-subscriber\"",
        "removed_transitive_packages = [\"nu-ansi-term\", \"tracing-log\", \"valuable\"]",
        "runtime_preservation",
        "rollback",
        "feature_graph_lines_before = 597",
        "feature_graph_lines_after = 569",
    ] {
        assert!(
            registry.contains(marker),
            "missing registry evidence: {marker}"
        );
    }
}

#[test]
fn duplicate_and_rejected_feature_changes_are_documented() {
    let registry =
        fs::read_to_string(root().join("docs/release_dependency_compilation_registry.toml"))
            .unwrap();
    for duplicate in ["hashbrown", "rustix", "unicode-width"] {
        assert!(registry.contains(&format!("name = \"{duplicate}\"")));
    }
    let governance =
        fs::read_to_string(root().join("docs/release_dependency_compilation_governance.md"))
            .unwrap();
    for marker in [
        "removing EnvFilter would change runtime log-level behavior",
        "Ratatui defaults remain",
        "No feature is removed",
        "No stronger wall-time claim is made",
        "identity validation rejects prior-commit binaries",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker: {marker}"
        );
    }
}

#[test]
fn release_artifact_identity_package_and_cache_guards_remain() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "cargo\", \"build\", \"--release\", \"--workspace\", \"--bins\", \"--example\", \"performance_baseline\", \"--locked\", \"-v",
        "validate_version_lines(lines, version, commit, target)",
        "report[\"release_cache_evidence\"]",
        "verify_package(package)",
        "package_verified",
    ] {
        assert!(script.contains(marker), "missing release protection: {marker}");
    }
}
