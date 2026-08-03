//! Category: Governance.

use std::{fs, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn cargo_toml() -> toml::Value {
    toml::from_str(&fs::read_to_string(root().join("Cargo.toml")).unwrap()).unwrap()
}

#[test]
fn build_reproducibility_inputs_are_pinned_and_locked() {
    let toolchain: toml::Value =
        toml::from_str(&fs::read_to_string(root().join("rust-toolchain.toml")).unwrap()).unwrap();
    let channel = toolchain["toolchain"]["channel"].as_str().unwrap();
    assert_eq!(
        channel.split('.').count(),
        3,
        "toolchain must pin exact stable release"
    );
    let components = toolchain["toolchain"]["components"].as_array().unwrap();
    for required in ["clippy", "rustfmt"] {
        assert!(components
            .iter()
            .any(|value| value.as_str() == Some(required)));
    }
    assert!(root().join("Cargo.lock").is_file());

    let release_script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for command in ["cargo", "check", "clippy", "test", "build"] {
        assert!(release_script.contains(&format!("\"{command}\"")));
    }
    assert!(release_script.matches("\"--locked\"").count() >= 4);
    for forbidden in ["SystemTime::now", "time.time(", "datetime.now", "random."] {
        assert!(!fs::read_to_string(root().join("build.rs"))
            .unwrap()
            .contains(forbidden));
    }
}

#[test]
fn version_metadata_is_complete_and_uses_package_version() {
    let package_version = cargo_toml()["package"]["version"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        moo::release::BUILD_IDENTITY.package_version,
        package_version
    );
    for value in [
        moo::release::BUILD_IDENTITY.build_commit,
        moo::release::BUILD_IDENTITY.build_timestamp,
        moo::release::BUILD_IDENTITY.rustc_version,
        moo::release::BUILD_IDENTITY.target_triple,
    ] {
        assert!(!value.trim().is_empty());
    }
    let daemon = moo::release::version_line("moo-daemon");
    let tui = moo::release::version_line("moo-tui");
    for line in [daemon, tui] {
        for marker in [
            package_version.as_str(),
            "commit=",
            "timestamp=",
            "rustc=",
            "target=",
        ] {
            assert!(
                line.contains(marker),
                "version identity missing {marker}: {line}"
            );
        }
    }
}

#[test]
fn release_artifact_manifest_is_complete_and_paths_exist() {
    let document = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    let manifest: toml::Value = toml::from_str(&document).unwrap();
    let binaries = manifest["binaries"].as_array().unwrap();
    let names: Vec<_> = binaries
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["moo-daemon", "moo-tui"]);
    for entry in manifest["package_files"].as_array().unwrap() {
        let path = entry["path"].as_str().unwrap();
        assert!(
            root().join(path).is_file(),
            "registered package file missing: {path}"
        );
        assert_eq!(entry["required"].as_bool(), Some(true));
    }
    for forbidden in ["artifacts/", "data/", ".env", "target/", "diagnostic"] {
        assert!(!document.contains(&format!("path = \"{forbidden}")));
    }
}

#[test]
fn compatibility_and_migration_surfaces_are_registered() {
    let release = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    let ipc = fs::read_to_string(root().join("docs/ipc_contract_registry.toml")).unwrap();
    for surface in [
        "configuration",
        "subscription persistence",
        "TUI preferences",
        "IPC",
    ] {
        assert!(release.contains(&format!("name = \"{surface}\"")));
    }
    assert!(release.contains("ipc_protocol_version = 1"));
    assert!(ipc.contains("protocol_version = 1"));
    assert!(ipc.contains("minimum_compatible_version = 1"));

    let example = fs::read_to_string(root().join("config/moo.example.toml")).unwrap();
    let config: moo::AppConfig = toml::from_str(&example).unwrap();
    config.validate().unwrap();
}

#[test]
fn release_check_automation_contains_all_mandatory_gates() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "cargo\", \"fmt\", \"--check",
        "--all-targets",
        "--all-features",
        "-D\", \"warnings",
        "runtime_performance_governance_tests",
        "daemon_tui_boundary_governance_tests",
        "architecture_refactoring_governance_tests",
        "architecture_modernization_roadmap_tests",
        "ipc_handlers_modularization_tests",
        "release_check_performance_optimization_tests",
        "release_validation_pipeline_optimization_tests",
        "developer_validation_workflow_tests",
        "release_pipeline_parallelization_tests",
        "release_critical_path_optimization_tests",
        "release_build_dependency_optimization_tests",
        "agent_workspace_policy_governance_tests",
        "release_cache_artifact_reuse_tests",
        "release_dependency_compilation_deep_dive_tests",
        "market_breadth_color_scaling_tests",
        "security_governance_tests",
        "release_engineering_governance_tests",
        "cargo-audit",
        "SHA256SUMS",
        "release-metadata.json",
        "git\", \"status\", \"--porcelain",
    ] {
        assert!(
            script.contains(marker),
            "release automation missing {marker}"
        );
    }
    let shell = fs::read_to_string(root().join("scripts/release-check.sh")).unwrap();
    assert!(shell.contains("release-check.py"));
}

#[test]
fn rollback_documentation_covers_binary_config_data_and_ipc_recovery() {
    let document = fs::read_to_string(root().join("docs/release_governance.md")).unwrap();
    for marker in [
        "## Rollback strategy",
        "restore both prior binaries together",
        "restore prior config",
        "restore persisted backups",
        "remove stale Unix socket",
        "Never run mismatched daemon/TUI versions",
        "## Failed release handling",
    ] {
        assert!(
            document.contains(marker),
            "rollback policy missing {marker}"
        );
    }
}

#[test]
fn build_script_metadata_is_deterministic_and_source_archive_safe() {
    let source = fs::read_to_string(root().join("build.rs")).unwrap();
    for marker in [
        "git\", &[\"rev-parse\", \"HEAD\"]",
        "--format=%ct",
        "SOURCE_DATE_EPOCH",
        "MOO_BUILD_RUSTC",
        "MOO_BUILD_TARGET",
        "cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH",
    ] {
        assert!(source.contains(marker), "build metadata missing {marker}");
    }
    for forbidden in ["date +", "SystemTime", "UNIX_EPOCH", "rand::", "hostname"] {
        assert!(
            !source.contains(forbidden),
            "build metadata contains nondeterminism {forbidden}"
        );
    }
}

#[test]
fn release_binary_version_flags_are_wired_without_runtime_dependencies() {
    let daemon =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon.rs")).unwrap();
    let command =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon/command.rs"))
            .unwrap();
    let tui = fs::read_to_string(root().join("crates/moo-tui-core/src/bin/moo-tui.rs")).unwrap();
    assert!(daemon.contains("moo::release::version_line(\"moo-daemon\")"));
    assert!(tui.contains("moo::release::version_line(\"moo-tui\")"));
    // 000S.10: --version is handled before lifecycle dispatch; the daemon
    // runtime resolution lives in the command module.
    assert!(daemon.find("--version").unwrap() < daemon.find("command::parse").unwrap());
    assert!(command.contains("DaemonStartup::resolve"));
    assert!(tui.find("--version").unwrap() < tui.find("moo::load_app_config()").unwrap());
}

#[test]
fn current_git_tag_if_matching_version_points_at_head() {
    let version = cargo_toml()["package"]["version"]
        .as_str()
        .unwrap()
        .to_string();
    let tag = format!("v{version}");
    let output = Command::new("git")
        .args(["rev-parse", "--verify", &format!("refs/tags/{tag}")])
        .current_dir(root())
        .output()
        .unwrap();
    if output.status.success() {
        let tagged = String::from_utf8(output.stdout).unwrap();
        let head = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(root())
            .output()
            .unwrap();
        assert_eq!(
            tagged.trim(),
            String::from_utf8(head.stdout).unwrap().trim()
        );
    }
}
