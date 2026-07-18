//! Category: Governance + Performance.

use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry() -> toml::Value {
    toml::from_str(&fs::read_to_string(root().join("docs/release_pipeline_registry.toml")).unwrap())
        .unwrap()
}

#[test]
fn pipeline_dependency_graph_is_complete_and_acyclic() {
    let registry = registry();
    let stages = registry["stages"].as_array().unwrap();
    let by_name: BTreeMap<_, _> = stages
        .iter()
        .map(|stage| (stage["name"].as_str().unwrap(), stage))
        .collect();
    assert_eq!(
        by_name.keys().copied().collect::<Vec<_>>(),
        [
            "binary_identity",
            "check",
            "checksum",
            "clippy",
            "format",
            "package",
            "performance",
            "release_build",
            "security_audit",
            "tests",
        ]
    );
    for (name, stage) in &by_name {
        for dependency in stage["depends_on"].as_array().unwrap() {
            let dependency = dependency.as_str().unwrap();
            assert!(
                by_name.contains_key(dependency),
                "{name} has unknown dependency {dependency}"
            );
            assert_ne!(*name, dependency);
        }
    }
    assert_eq!(
        by_name["release_build"]["depends_on"][0].as_str(),
        Some("tests")
    );
    assert_eq!(
        by_name["security_audit"]["depends_on"][0].as_str(),
        Some("tests")
    );
    assert!(by_name["package"]["depends_on"]
        .as_array()
        .unwrap()
        .iter()
        .any(|value| value.as_str() == Some("binary_identity")));
}

#[test]
fn every_consumed_artifact_has_one_producer_and_validity_policy() {
    let registry = registry();
    let artifacts = registry["artifacts"].as_array().unwrap();
    let mut producers = BTreeMap::new();
    for artifact in artifacts {
        let name = artifact["name"].as_str().unwrap();
        assert!(producers
            .insert(name, artifact["producer"].as_str().unwrap())
            .is_none());
        assert!(!artifact["validity"].as_array().unwrap().is_empty());
        assert!(!artifact["stale_policy"].as_str().unwrap().is_empty());
    }
    for stage in registry["stages"].as_array().unwrap() {
        if let Some(consumes) = stage.get("consumes") {
            for artifact in consumes.as_array().unwrap() {
                assert!(producers.contains_key(artifact.as_str().unwrap()));
            }
        }
    }
    assert_eq!(producers["performance_baseline"], "release_build");
    assert_eq!(producers["release_package"], "package");
    assert_eq!(producers["SHA256SUMS"], "checksum");
}

#[test]
fn parallel_groups_never_run_dependent_cargo_commands_together() {
    let registry = registry();
    let stages = registry["stages"].as_array().unwrap();
    let release_preparation: Vec<_> = stages
        .iter()
        .filter(|stage| stage["parallel_group"].as_str() == Some("release_preparation"))
        .collect();
    assert_eq!(release_preparation.len(), 2);
    assert!(release_preparation
        .iter()
        .any(|stage| stage["name"].as_str() == Some("release_build")));
    assert!(release_preparation
        .iter()
        .any(|stage| stage["name"].as_str() == Some("security_audit")));
    assert_eq!(
        release_preparation
            .iter()
            .filter(|stage| stage["kind"].as_str().unwrap().starts_with("cargo_"))
            .count(),
        1
    );

    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(script.contains("run_parallel(release_tasks, report, group=\"release_preparation\")"));
    assert!(script.contains("thread.join()"));
    assert!(!script.contains("parallel_group=\"cargo_validation\""));
}

#[test]
fn release_gate_completeness_and_package_verification_are_preserved() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "cargo\", \"fmt\", \"--check",
        "cargo\", \"check\", \"--all-targets\", \"--all-features\", \"--locked",
        "cargo\", \"clippy\", \"--all-targets\", \"--all-features\", \"--locked",
        "cargo\", \"test\", \"--all-targets\", \"--all-features\", \"--locked",
        "cargo\", \"build\", \"--release\", \"--bins\", \"--example\", \"performance_baseline\", \"--locked",
        "cargo\", \"audit\", \"--no-fetch",
        "validate_version_lines",
        "verify_package(package)",
        "package_verified",
    ] {
        assert!(script.contains(marker), "missing release protection {marker}");
    }
}

#[test]
fn parallel_failure_propagation_joins_and_reports_all_started_stages() {
    let script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    for marker in [
        "errors: dict[str, str]",
        "for thread in threads:\n        thread.join()",
        "\"failures\": errors",
        "if errors:",
        "parallel group {group!r} failed",
    ] {
        assert!(
            script.contains(marker),
            "missing failure propagation {marker}"
        );
    }

    let probe = r#"
import importlib.util
import threading
spec = importlib.util.spec_from_file_location('release_check', 'scripts/release-check.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
report = {'commands': [], 'timeline': {}, 'parallel_groups': [], 'report_lock': threading.Lock(), 'validation_profile': 'release'}
tasks = [
    {'argv': ['python3', '-c', 'import sys; sys.exit(7)'], 'stage': 'fails', 'depends_on': ['tests']},
    {'argv': ['python3', '-c', 'print(\"joined\")'], 'stage': 'joins', 'capture': True, 'depends_on': ['tests']},
]
try:
    module.run_parallel(tasks, report, group='probe')
except RuntimeError:
    assert len(report['commands']) == 2
    assert report['parallel_groups'][0]['failures'].keys() == {'fails'}
else:
    raise AssertionError('parallel failure was not propagated')
"#;
    let output = Command::new("python3")
        .args(["-c", probe])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn governance_documents_contention_cache_and_stale_artifact_rules() {
    let governance = fs::read_to_string(root().join("docs/release_governance.md")).unwrap();
    let registry = fs::read_to_string(root().join("docs/release_pipeline_registry.toml")).unwrap();
    for marker in [
        "offline security audit",
        "never reads or writes Cargo build artifacts",
        "all Cargo commands that share target state remain serial",
        "every reusable artifact has one producer",
        "command results themselves are never cached",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker {marker}"
        );
    }
    for marker in [
        "only dependency-independent non-Cargo stages may overlap Cargo",
        "Cargo fingerprints may reuse local artifacts",
        "current release build exited zero",
        "identity validation rejects stale commit metadata",
        "verify_package recomputes every digest",
    ] {
        assert!(
            registry.contains(marker),
            "missing registry marker {marker}"
        );
    }
}
