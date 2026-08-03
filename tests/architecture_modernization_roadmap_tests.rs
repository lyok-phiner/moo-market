//! Category: Architecture + Governance.

use std::{collections::BTreeSet, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry(path: &str) -> toml::Value {
    toml::from_str(&fs::read_to_string(root().join(path)).unwrap()).unwrap()
}

#[test]
fn roadmap_covers_every_oversized_module_exactly_once() {
    let modularity = registry("docs/architecture_modularity_registry.toml");
    let roadmap = registry("docs/architecture_modernization_registry.toml");
    let oversized: BTreeSet<_> = modularity["oversized_modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    let candidates = roadmap["candidates"].as_array().unwrap();
    let planned: BTreeSet<_> = candidates
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    assert_eq!(planned, oversized);
    assert_eq!(planned.len(), candidates.len(), "duplicate roadmap path");
    assert_eq!(
        roadmap["oversized_module_count"].as_integer(),
        Some(oversized.len() as i64)
    );
}

#[test]
fn every_candidate_has_complete_owner_boundary_migration_and_rollback_data() {
    let roadmap = registry("docs/architecture_modernization_registry.toml");
    for candidate in roadmap["candidates"].as_array().unwrap() {
        for field in [
            "path",
            "owner",
            "responsibility",
            "extraction",
            "risk",
            "compatibility",
            "rollback",
            "desired_outcome",
        ] {
            assert!(
                !candidate[field].as_str().unwrap().trim().is_empty(),
                "{} missing {field}",
                candidate["path"].as_str().unwrap()
            );
        }
        for field in ["target_modules", "prerequisites", "focused_tests"] {
            assert!(
                !candidate[field].as_array().unwrap().is_empty(),
                "{} missing {field}",
                candidate["path"].as_str().unwrap()
            );
        }
        assert!(candidate["wave"].as_integer().unwrap() >= 1);
    }
}

#[test]
fn migration_order_is_unique_and_priority_candidates_lead() {
    let roadmap = registry("docs/architecture_modernization_registry.toml");
    let candidates = roadmap["candidates"].as_array().unwrap();
    let orders: BTreeSet<_> = candidates
        .iter()
        .map(|entry| entry["order"].as_integer().unwrap())
        .collect();
    assert_eq!(orders.len(), candidates.len());
    assert_eq!(orders.len(), candidates.len());
    assert!(orders.iter().all(|o| *o >= 3), "all orders must be >= 3");
    let ordered: Vec<_> = candidates
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        ordered[0],
        "crates/moo-daemon-core/src/daemon/lifecycle_config.rs"
    );
    let completed = roadmap["completed_candidates"].as_array().unwrap();
    assert_eq!(completed.len(), 4);
    assert_eq!(completed[0]["order"].as_integer(), Some(2));
    assert_eq!(completed[1]["order"].as_integer(), Some(3));
    assert_eq!(completed[2]["order"].as_integer(), Some(4));
    assert_eq!(completed[3]["order"].as_integer(), Some(6));
    assert_eq!(
        completed[0]["path"].as_str(),
        Some("crates/moo-daemon-core/src/ipc/handlers.rs")
    );
    assert_eq!(
        completed[1]["path"].as_str(),
        Some("crates/moo-tui-core/src/tui/model_types.rs")
    );
    assert_eq!(
        completed[2]["path"].as_str(),
        Some("crates/moo-tui-core/src/tui/render.rs")
    );
    assert_eq!(
        completed[3]["path"].as_str(),
        Some("crates/moo-daemon-core/src/daemon/service_watchlist.rs")
    );
}

#[test]
fn candidate_owners_match_modularity_and_dependency_governance() {
    let modularity = registry("docs/architecture_modularity_registry.toml");
    let dependency = registry("docs/architecture_dependency_registry.toml");
    let roadmap = registry("docs/architecture_modernization_registry.toml");
    let known_owner_roles: BTreeSet<_> = dependency["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["owner"].as_str().unwrap())
        .collect();
    for candidate in roadmap["candidates"].as_array().unwrap() {
        let path = candidate["path"].as_str().unwrap();
        let owner = candidate["owner"].as_str().unwrap();
        let source = modularity["oversized_modules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["path"].as_str() == Some(path))
            .unwrap();
        assert_eq!(source["owner"].as_str(), Some(owner));
        assert!(known_owner_roles.contains(owner), "unknown owner {owner}");
    }
}

#[test]
fn scc_migration_defines_target_edges_compatibility_phases_and_rollback() {
    let roadmap = registry("docs/architecture_modernization_registry.toml");
    let migrations = roadmap["scc_migrations"].as_array().unwrap();
    assert_eq!(migrations.len(), 1);
    let migration = &migrations[0];
    assert_eq!(migration["current_members"].as_array().unwrap().len(), 2);
    assert_eq!(migration["target_scc_count"].as_integer(), Some(0));
    assert_eq!(
        migration["implementation_authorized"].as_bool(),
        Some(false)
    );
    assert!(migration["remove_edges"].as_array().unwrap().len() >= 2);
    assert!(migration["retain_edges"].as_array().unwrap().len() >= 4);
    assert!(
        migration["compatibility_requirements"]
            .as_array()
            .unwrap()
            .len()
            >= 7
    );
    assert_eq!(migration["phases"].as_array().unwrap().len(), 6);
    assert!(migration["dto_strategy"]
        .as_str()
        .unwrap()
        .contains("data-only"));
    assert!(migration["rollback"]
        .as_str()
        .unwrap()
        .contains("both previous binaries"));

    let document =
        fs::read_to_string(root().join("docs/architecture_modernization_roadmap.md")).unwrap();
    for marker in [
        "## SCC target architecture",
        "## DTO extraction strategy",
        "## SCC compatibility requirements",
        "## SCC migration phases",
        "## SCC rollback path",
        "known SCC count becomes zero",
    ] {
        assert!(document.contains(marker), "missing roadmap marker {marker}");
    }
}

#[test]
fn safety_model_requires_graph_ownership_state_ipc_performance_and_rollback() {
    let roadmap = registry("docs/architecture_modernization_registry.toml");
    let evidence: BTreeSet<_> = roadmap["safety_model"]["required_evidence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    for required in [
        "before_dependency_graph",
        "after_dependency_graph",
        "ownership_impact",
        "state_ownership_impact",
        "ipc_impact",
        "performance_impact",
        "rollback_plan",
    ] {
        assert!(
            evidence.contains(required),
            "missing safety evidence {required}"
        );
    }
    let document =
        fs::read_to_string(root().join("docs/architecture_modernization_roadmap.md")).unwrap();
    for marker in [
        "## Refactoring safety model",
        "## Entry and exit gates",
        "before and after dependency edges",
        "state ownership",
        "five-run evidence",
        "rollback compatibility",
    ] {
        assert!(document.contains(marker), "missing safety marker {marker}");
    }
}

#[test]
fn roadmap_prohibits_mechanical_splits_dumping_modules_and_owner_changes() {
    let document =
        fs::read_to_string(root().join("docs/architecture_modernization_roadmap.md")).unwrap();
    for marker in [
        "never by arbitrary line ranges",
        "Preserve the registered domain, daemon, IPC, TUI, infrastructure, and renderer owners",
        "Do not create `common`, `shared`, `utils`, or `misc` modules",
        "Do not combine architecture extraction with feature, wire, persistence, configuration, or policy changes",
    ] {
        assert!(document.contains(marker), "missing prohibition {marker}");
    }
    let roadmap = registry("docs/architecture_modernization_registry.toml");
    assert_eq!(roadmap["implementation_authorized"].as_bool(), Some(false));
}

#[test]
fn roadmap_governance_is_integrated_into_phase_testing_and_release() {
    let phase = fs::read_to_string(root().join("docs/phase-template.md")).unwrap();
    assert!(phase.contains("## Architecture Modernization Roadmap Impact"));
    let strategy = fs::read_to_string(root().join("docs/testing-strategy.md")).unwrap();
    assert!(strategy.contains("architecture_modernization_registry.toml"));
    let categories = fs::read_to_string(root().join("tests/test_category_registry.toml")).unwrap();
    assert!(categories.contains("tests/architecture_modernization_roadmap_tests.rs"));
    let change_map =
        fs::read_to_string(root().join("test-manifests/change-test-map.toml")).unwrap();
    assert!(change_map.contains("architecture_modernization_roadmap_tests"));
    let release_script = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(release_script.contains("architecture_modernization_roadmap_tests"));
    let release = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    for artifact in [
        "docs/architecture_modernization_roadmap.md",
        "docs/architecture_modernization_registry.toml",
    ] {
        assert!(
            release.contains(artifact),
            "release inventory missing {artifact}"
        );
    }
}
