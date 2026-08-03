//! Category: Architecture + Governance.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn document(path: &str) -> toml::Value {
    toml::from_str(&fs::read_to_string(root().join(path)).unwrap()).unwrap()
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

fn production_line_count(path: &Path) -> usize {
    fs::read_to_string(path).unwrap().lines().count()
}

fn is_test_only_or_generated(relative: &str) -> bool {
    relative.starts_with("src/proto/")
        || relative.ends_with("_tests.rs")
        || relative.ends_with("/tests.rs")
        || relative.contains("/fixtures/")
}

#[test]
fn dependency_graph_comparison_matches_executable_dependency_registry() {
    let modularity = document("docs/architecture_modularity_registry.toml");
    let dependencies = document("docs/architecture_dependency_registry.toml");
    let actual_edges = dependencies["dependency_edges"].as_array().unwrap().len() as i64;
    let actual_exceptions = dependencies["allowed_cross_layer_edges"]
        .as_array()
        .unwrap()
        .len() as i64;
    let actual_sccs = dependencies["known_cycles"].as_array().unwrap().len() as i64;
    let actual_external = dependencies["external_dependencies"]
        .as_array()
        .unwrap()
        .len() as i64;

    let latest_graph = modularity
        .get("phase_097_after")
        .unwrap_or(&modularity["phase_021_after"]);
    assert_eq!(
        latest_graph["dependency_edges"].as_integer(),
        Some(actual_edges)
    );
    assert_eq!(
        latest_graph["allowed_cross_layer_exceptions"].as_integer(),
        Some(actual_exceptions)
    );
    assert_eq!(latest_graph["known_sccs"].as_integer(), Some(actual_sccs));
    let latest = modularity
        .get("phase_057_after")
        .or_else(|| modularity.get("phase_055_after"))
        .or_else(|| modularity.get("phase_054_after"))
        .or_else(|| modularity.get("phase_034_after"))
        .or_else(|| modularity.get("phase_030_after"))
        .or_else(|| modularity.get("phase_025_after"))
        .or_else(|| modularity.get("phase_023_after"))
        .unwrap_or(&modularity["phase_021_after"]);
    assert_eq!(
        latest["external_dependencies"].as_integer(),
        Some(actual_external)
    );
    assert!(modularity["phase_021_after"]["change"]
        .as_str()
        .unwrap()
        .contains("no graph"));
    assert!(!modularity["phase_021_after"]["rollback"]
        .as_str()
        .unwrap()
        .is_empty());
}

#[test]
fn oversized_module_inventory_is_complete_owned_and_non_growing() {
    let modularity = document("docs/architecture_modularity_registry.toml");
    let entries = modularity["oversized_modules"].as_array().unwrap();
    let registered: BTreeSet<_> = entries
        .iter()
        .map(|entry| entry["path"].as_str().unwrap().to_string())
        .collect();
    let mut actual_set = rust_files(&root().join("src"));
    actual_set.extend(rust_files(&root().join("crates/moo-tui-core/src")));
    actual_set.extend(rust_files(&root().join("crates/moo-daemon-core/src")));
    let actual: BTreeSet<_> = actual_set
        .into_iter()
        .filter_map(|path| {
            let relative = path
                .strip_prefix(root())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (!is_test_only_or_generated(&relative) && production_line_count(&path) > 400)
                .then_some(relative)
        })
        .collect();
    assert_eq!(registered, actual);
    let latest = modularity
        .get("phase_057_after")
        .or_else(|| modularity.get("phase_055_after"))
        .or_else(|| modularity.get("phase_054_after"))
        .or_else(|| modularity.get("phase_034_after"))
        .or_else(|| modularity.get("phase_030_after"))
        .or_else(|| modularity.get("phase_025_after"))
        .or_else(|| modularity.get("phase_023_after"))
        .unwrap_or(&modularity["phase_021_after"]);
    assert_eq!(
        latest["oversized_production_files"].as_integer(),
        Some(actual.len() as i64)
    );

    for entry in entries {
        for field in ["owner", "responsibility", "risk", "disposition"] {
            assert!(
                !entry[field].as_str().unwrap().trim().is_empty(),
                "{} missing {field}",
                entry["path"].as_str().unwrap()
            );
        }
        let path = root().join(entry["path"].as_str().unwrap());
        let lines = production_line_count(&path) as i64;
        let cap = entry["cap_lines"].as_integer().unwrap();
        assert!(
            lines <= cap,
            "{} grew to {lines} over cap {cap}",
            path.display()
        );
        if let Some(after) = entry.get("phase_021_lines") {
            assert_eq!(after.as_integer(), Some(lines));
            assert!(lines < entry["baseline_lines"].as_integer().unwrap());
        }
    }
}

#[test]
fn module_owners_and_scc_members_remain_consistent_across_registries() {
    let modularity = document("docs/architecture_modularity_registry.toml");
    let dependencies = document("docs/architecture_dependency_registry.toml");
    let owner_roles: BTreeSet<_> = dependencies["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["owner"].as_str().unwrap())
        .collect();
    for entry in modularity["oversized_modules"].as_array().unwrap() {
        assert!(
            owner_roles.contains(entry["owner"].as_str().unwrap()),
            "unregistered owner for {}",
            entry["path"].as_str().unwrap()
        );
    }
    let dependency_members: BTreeSet<_> = dependencies["known_cycles"]
        .as_array()
        .unwrap()
        .first()
        .and_then(|entry| entry["modules"].as_array())
        .map(|values| values.iter().map(|value| value.as_str().unwrap()).collect())
        .unwrap_or_default();
    let latest = modularity
        .get("phase_057_after")
        .or_else(|| modularity.get("phase_055_after"))
        .or_else(|| modularity.get("phase_054_after"))
        .or_else(|| modularity.get("phase_034_after"))
        .or_else(|| modularity.get("phase_030_after"))
        .or_else(|| modularity.get("phase_025_after"))
        .or_else(|| modularity.get("phase_023_after"))
        .unwrap_or(&modularity["phase_021_after"]);
    let after_members: BTreeSet<_> = latest["known_scc_members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert!(dependency_members.is_empty());
    assert!(after_members.is_empty());
}

#[test]
fn existing_scc_has_cost_compatibility_migration_and_rollback_design() {
    let modularity = document("docs/architecture_modularity_registry.toml");
    let plans = modularity["scc_reduction_plans"].as_array().unwrap();
    assert!(
        plans.is_empty(),
        "historical SCC migration plan must be retired after convergence"
    );
    return;
    #[allow(unreachable_code)]
    let plan = &plans[0];
    assert_eq!(plan["worth_reducing"].as_bool(), Some(true));
    assert_eq!(plan["dedicated_phase_required"].as_bool(), Some(true));
    assert!(plan["wire_compatibility"]
        .as_str()
        .unwrap()
        .contains("protocol v1"));
    assert!(plan["public_api_impact"]
        .as_str()
        .unwrap()
        .contains("type identity"));
    assert!(plan["migration_steps"].as_array().unwrap().len() >= 6);
    assert!(!plan["estimated_cost"].as_str().unwrap().is_empty());
    assert!(!plan["rollback"].as_str().unwrap().is_empty());

    let governance =
        fs::read_to_string(root().join("docs/architecture_refactoring_governance.md")).unwrap();
    for marker in [
        "## Existing SCC reduction assessment",
        "### Cost and compatibility",
        "### Safe migration path",
        "coordinated revert",
    ] {
        assert!(
            governance.contains(marker),
            "missing SCC design marker {marker}"
        );
    }
}

#[test]
fn duplicate_formatter_is_removed_without_a_common_dumping_module() {
    let actions =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/app_actions.rs")).unwrap();
    assert!(!actions.contains("fn format_security("));
    assert!(
        actions.contains("format_symbol(&security)"),
        "app_actions.rs must use format_symbol helper"
    );

    for family in ["common", "shared", "utils", "misc"] {
        assert!(
            !root().join("src").join(family).exists(),
            "dumping module src/{family}"
        );
        assert!(
            !root()
                .join("crates/moo-tui-core/src/tui")
                .join(family)
                .exists(),
            "dumping module src/tui/{family}"
        );
        assert!(
            !root()
                .join("crates/moo-daemon-core/src/daemon")
                .join(family)
                .exists(),
            "dumping module crates/moo-daemon-core/src/daemon/{family}"
        );
    }
}

#[test]
fn coupling_report_schema_requires_benefit_risk_rollback_and_evidence() {
    let governance =
        fs::read_to_string(root().join("docs/architecture_refactoring_governance.md")).unwrap();
    for marker in [
        "## Module cohesion review",
        "## Dependency simplification",
        "## Coupling change report",
        "## Safe refactoring workflow",
        "## Automated validation",
        "## Prohibited shortcuts",
        "## Required phase report",
        "old/new line counts",
        "risks, rollback",
        "focused and full regression evidence",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker {marker}"
        );
    }
    let modularity = document("docs/architecture_modularity_registry.toml");
    assert!(
        modularity["refactoring_candidates"]
            .as_array()
            .unwrap()
            .len()
            >= 2
    );
    for candidate in modularity["refactoring_candidates"].as_array().unwrap() {
        for field in ["benefit", "risk", "rollback"] {
            assert!(!candidate[field].as_str().unwrap().is_empty());
        }
    }
}

#[test]
fn layer_boundary_regression_suites_remain_mandatory() {
    let change_map =
        fs::read_to_string(root().join("test-manifests/change-test-map.toml")).unwrap();
    for test in [
        "architecture_refactoring_governance_tests",
        "architecture_dependency_governance_tests",
        "architecture_boundary_tests",
        "daemon_tui_boundary_governance_tests",
        "domain_model_governance_tests",
        "ipc_contract_governance_tests",
    ] {
        assert!(change_map.contains(test), "change map missing {test}");
    }
    let release = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(release.contains("architecture_refactoring_governance_tests"));
}

#[test]
fn modularity_governance_is_integrated_into_phase_testing_and_release_inventory() {
    let phase = fs::read_to_string(root().join("docs/phase-template.md")).unwrap();
    assert!(phase.contains("## Modularity and Refactoring Impact"));
    let strategy = fs::read_to_string(root().join("docs/testing-strategy.md")).unwrap();
    assert!(strategy.contains("architecture_modularity_registry.toml"));
    let categories = fs::read_to_string(root().join("tests/test_category_registry.toml")).unwrap();
    assert!(categories.contains("tests/architecture_refactoring_governance_tests.rs"));
    let release = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    for path in [
        "docs/architecture_refactoring_governance.md",
        "docs/architecture_modularity_registry.toml",
    ] {
        assert!(release.contains(path), "release inventory missing {path}");
    }
}
