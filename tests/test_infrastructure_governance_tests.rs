//! Category: Governance + Fixture.

#[path = "support/mod.rs"]
mod support;

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use support::FixtureLoader;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    fn visit(dir: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, paths);
            } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                paths.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    visit(dir, &mut paths);
    paths.sort();
    paths
}

fn registry_paths() -> Vec<String> {
    let registry = fs::read_to_string(root().join("tests/fixture_registry.toml")).unwrap();
    registry
        .lines()
        .filter_map(|line| line.trim().strip_prefix("path = \""))
        .map(|value| value.trim_end_matches('"').to_string())
        .collect()
}

fn disk_fixture_paths() -> Vec<String> {
    let fixture_root = FixtureLoader::new().root().to_path_buf();
    fn visit(root: &Path, dir: &Path, paths: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, paths);
            } else {
                paths.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut paths = Vec::new();
    visit(&fixture_root, &fixture_root, &mut paths);
    paths.sort();
    paths
}

#[test]
fn fixture_registry_is_complete_and_has_no_stale_entries() {
    let registered: BTreeSet<_> = registry_paths().into_iter().collect();
    let on_disk: BTreeSet<_> = disk_fixture_paths().into_iter().collect();
    assert_eq!(registered, on_disk);
    assert!(!registered.is_empty());
}

#[test]
fn fixture_loader_is_manifest_rooted_and_cwd_independent() {
    let loader = FixtureLoader::new();
    assert!(loader.root().is_absolute());
    assert!(loader.root().ends_with(Path::new("tests").join("fixtures")));
    let fixture = loader.require("ipc/get_status_v1.json");
    assert!(fixture.is_absolute());
    assert!(fixture.is_file());
}

#[test]
fn fixture_loader_reads_registered_fixture() {
    let paths = disk_fixture_paths();
    assert!(!paths.is_empty());
}

#[test]
#[should_panic(expected = "required fixture is missing")]
fn missing_fixture_fails_with_explicit_path() {
    FixtureLoader::new().require("config/does-not-exist.toml");
}

#[test]
#[should_panic(expected = "must not escape")]
fn fixture_loader_rejects_parent_traversal() {
    FixtureLoader::new().require("../Cargo.toml");
}

#[test]
fn fixture_names_are_domain_named_not_phase_named() {
    for path in disk_fixture_paths() {
        let lower = path.to_ascii_lowercase();
        assert!(!lower.contains("phase-"), "phase fixture name: {path}");
        assert!(!lower.contains("phase_"), "phase fixture name: {path}");
        assert!(
            !lower
                .split(|character: char| !character.is_ascii_alphanumeric())
                .any(|part| {
                    part.strip_prefix("phase").is_some_and(|suffix| {
                        !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit())
                    })
                }),
            "phase fixture name: {path}"
        );
    }
}

#[test]
fn tests_do_not_reference_artifacts_or_phase_named_fixture_paths() {
    for area in ["src", "tests"] {
        for path in rust_files(&root().join(area)) {
            if path.ends_with("test_infrastructure_governance_tests.rs") {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            for forbidden in [
                "artifacts/phase-",
                "artifacts/phase_",
                "tests/fixtures/phase",
            ] {
                assert!(
                    !source.contains(forbidden),
                    "{} contains forbidden fixture path {forbidden}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn production_tests_do_not_open_bare_relative_fixture_files() {
    let source =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/rate_limit_state.rs"))
            .unwrap();
    assert!(!source.contains("Path::new(\"artifacts/"));
    assert!(source.contains("pub(crate) use moo_rate_limit::*"));
}

#[test]
fn governance_defines_all_test_categories() {
    let document =
        fs::read_to_string(root().join("docs/test_infrastructure_governance.md")).unwrap();
    for category in [
        "Unit",
        "Integration",
        "Governance",
        "Architecture",
        "Performance",
        "Boundary",
        "Fixture",
        "Smoke",
    ] {
        assert!(
            document.contains(&format!("| {category} |")),
            "missing category {category}"
        );
    }
}

fn walk_rs_files(dir: PathBuf) -> Vec<PathBuf> {
    fn visit(dir: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                // Shared test-support modules are imported, not category-registered targets.
                if path.file_name().is_some_and(|name| name == "support") {
                    continue;
                }
                visit(&path, paths);
            } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                paths.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    visit(&dir, &mut paths);
    paths.sort();
    paths
}

#[test]
fn every_integration_test_target_has_exactly_one_category() {
    let registry = fs::read_to_string(root().join("tests/test_category_registry.toml")).unwrap();
    let registered: Vec<_> = registry
        .lines()
        .filter_map(|line| line.trim().strip_prefix("path = \""))
        .map(|value| value.trim_end_matches('"').to_string())
        .collect();
    let registered_set: BTreeSet<_> = registered.iter().cloned().collect();
    assert_eq!(
        registered.len(),
        registered_set.len(),
        "duplicate test category entry"
    );

    let actual: BTreeSet<_> = walk_rs_files(root().join("tests"))
        .into_iter()
        .map(|path| {
            format!(
                "tests/{}",
                path.strip_prefix(root().join("tests"))
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            )
        })
        .collect();
    assert_eq!(registered_set, actual);

    for category in [
        "Unit",
        "Integration",
        "Governance",
        "Architecture",
        "Performance",
        "Boundary",
        "Fixture",
        "Smoke",
    ] {
        assert!(
            category == "Unit" || registry.contains(&format!("category = \"{category}\"")),
            "category {category} has no registered integration target"
        );
    }
}

#[test]
fn fixture_registry_entries_declare_required_metadata() {
    let registry = fs::read_to_string(root().join("tests/fixture_registry.toml")).unwrap();
    for marker in [
        "version = 1",
        "root = \"tests/fixtures\"",
        "id = ",
        "path = ",
        "format = ",
        "category = \"fixture\"",
        "owner_test = ",
        "purpose = ",
        "external_dependencies = []",
    ] {
        assert!(registry.contains(marker), "registry missing {marker}");
    }
}

#[test]
fn daemon_tests_growth_guard_requires_dedicated_domain_files() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("crates/moo-daemon-core/tests/daemon_tests.rs");
    let lines = fs::read_to_string(&path).unwrap().lines().count();
    // 000S.14: the file moved to crates/moo-daemon-core/tests/; the cap tracks
    // the post-move line count (imports expanded during the extraction).
    // v0.0.6: cap aligned 8566→8760 — the static-metadata refresh acceptance
    // tests (P191F/P192A) landed here and share this file's private fixtures.
    // Splitting daemon_tests.rs into per-domain files with a shared fixture
    // module is a recorded GOV-007 candidate; do not add further tests here.
    assert!(
        lines <= 8760,
        "Do not add tests to daemon_tests.rs; create a dedicated test file. Current lines: {lines}"
    );
}
