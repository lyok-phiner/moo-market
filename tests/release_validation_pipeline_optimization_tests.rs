//! Category: Governance + Performance.

use std::{fs, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn release_profile_preserves_every_mandatory_command() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "cargo\", \"fmt\", \"--check",
        "cargo\", \"check\", \"--all-targets\", \"--all-features\", \"--locked",
        "cargo\", \"clippy\", \"--all-targets\", \"--all-features\", \"--locked",
        "cargo\", \"test\", \"--all-targets\", \"--all-features\", \"--locked",
        "cargo\", \"build\", \"--release\", \"--workspace\", \"--bins\", \"--example\", \"performance_baseline\", \"--locked",
        "scripts/performance-benchmark.sh\", \"check\", \"--runs\", \"5\", \"--skip-build",
        "cargo\", \"audit\", \"--no-fetch",
        "verify_package(package)",
    ] {
        assert!(script.contains(marker), "missing release gate {marker}");
    }
    assert!(script.contains("default=\"release\""));
}

#[test]
fn validation_compilation_omits_only_nonsemantic_artifacts() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "\"CARGO_INCREMENTAL\": \"0\"",
        "\"CARGO_PROFILE_DEV_DEBUG\": \"0\"",
        "\"CARGO_PROFILE_TEST_DEBUG\": \"0\"",
        "env={**os.environ, **VALIDATION_ENV",
    ] {
        assert!(
            script.contains(marker),
            "missing compilation policy {marker}"
        );
    }
    assert!(!script.contains("RUSTFLAGS"));
    assert!(!script.contains("--no-run"));
    assert!(!script.contains("--quiet"));
}

#[test]
fn profiles_are_explicit_and_package_requires_release() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(script.contains("VALIDATION_PROFILES = (\"developer\", \"pre-merge\", \"release\")"));
    assert!(script.contains("if args.validation_profile == \"developer\""));
    assert!(script.contains("if args.validation_profile == \"pre-merge\""));
    assert!(script.contains("package assembly requires --validation-profile release"));

    let output = Command::new("python3")
        .args([
            "scripts/release-check.py",
            "--allow-dirty",
            "--validation-profile",
            "developer",
            "--package-dir",
            "/tmp/moo-invalid-developer-package",
        ])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("package assembly requires --validation-profile release"));
}

#[test]
fn command_dependency_graph_is_reported_and_ordered() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "\"cargo_invocation_graph\"",
        "{\"stage\": \"check\", \"depends_on\": [\"format\"]}",
        "{\"stage\": \"clippy\", \"depends_on\": [\"check\"]}",
        "{\"stage\": \"tests\", \"depends_on\": [\"clippy\"]",
        "{\"stage\": \"release_build\", \"depends_on\": [\"clippy\"]",
        "{\"stage\": \"security_audit\", \"depends_on\": [\"clippy\"]",
        "{\"stage\": \"performance\", \"depends_on\": [\"release_build\"]",
        "depends_on=[\"release_build\"]",
    ] {
        assert!(
            script.contains(marker),
            "missing dependency evidence {marker}"
        );
    }
}

#[test]
fn artifact_identity_and_checksum_guards_remain_mandatory() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "validate_version_lines",
        "commit={commit}",
        "target={target}",
        "def verify_package",
        "package checksum mismatch",
        "package inventory mismatch",
        "package_verified",
    ] {
        assert!(script.contains(marker), "missing artifact guard {marker}");
    }
}

#[test]
fn release_governance_documents_profiles_and_no_false_cache() {
    let governance = fs::read_to_string(root().join("docs/release_governance.md")).unwrap();
    for marker in [
        "`CARGO_INCREMENTAL=0`",
        "`CARGO_PROFILE_DEV_DEBUG=0`",
        "`CARGO_PROFILE_TEST_DEBUG=0`",
        "`developer` runs format",
        "`pre-merge` adds the mandatory full",
        "`release` is the default",
        "not substitutes for the default release gate",
        "hide warnings",
        "reuse a false cache result",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker {marker}"
        );
    }
}
