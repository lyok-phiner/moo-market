//! Category: Architecture.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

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

fn registry() -> toml::Value {
    toml::from_str(
        &fs::read_to_string(root().join("docs/architecture_dependency_registry.toml")).unwrap(),
    )
    .unwrap()
}

#[test]
fn ownership_registry_covers_all_top_level_production_modules() {
    let registry = registry();
    let modules: BTreeSet<_> = registry["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    for required in [
        "api_types",
        "api_facade",
        "client",
        "config",
        "proto",
        "transport",
        "opend",
        "daemon",
        "ipc_contract",
        "ipc_session",
        "tui_application",
        "tui_feature_domain",
        "renderers",
        "bin",
    ] {
        assert!(
            modules.contains(required),
            "missing module owner for {required}"
        );
    }
    for entry in registry["modules"].as_array().unwrap() {
        for field in [
            "name",
            "path",
            "layer",
            "owner",
            "responsibility",
            "allowed_dependencies",
            "forbidden_dependencies",
        ] {
            assert!(
                entry.get(field).is_some(),
                "module missing {field}: {entry:?}"
            );
        }
    }
    let layers: BTreeSet<_> = registry["layers"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|entry| entry["modules"].as_array().unwrap())
        .map(|value| value.as_str().unwrap())
        .collect();
    for family in [
        "api_types",
        "config",
        "proto",
        "transport",
        "opend",
        "daemon",
        "client",
        "ipc",
        "tui",
        "bin",
    ] {
        assert!(layers.contains(family), "layer registry missing {family}");
    }
}

#[test]
fn declared_dependency_graph_has_only_the_registered_contained_cycle() {
    let registry = registry();
    let edges: Vec<_> = registry["dependency_edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["from"].as_str().unwrap(),
                entry["to"].as_str().unwrap(),
            )
        })
        .collect();
    let mut graph: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (from, to) in edges {
        graph.entry(from).or_default().push(to);
    }
    fn reaches<'a>(
        graph: &BTreeMap<&'a str, Vec<&'a str>>,
        start: &'a str,
        current: &'a str,
        seen: &mut BTreeSet<&'a str>,
    ) -> bool {
        if !seen.insert(current) {
            return false;
        }
        graph.get(current).is_some_and(|next| {
            next.iter()
                .any(|target| *target == start || reaches(graph, start, target, seen))
        })
    }
    let mut cycle_members = BTreeSet::new();
    for node in graph.keys() {
        if reaches(&graph, node, node, &mut BTreeSet::new()) {
            cycle_members.insert(*node);
        }
    }
    assert_eq!(cycle_members, BTreeSet::from(["daemon", "ipc_contract"]));
    let known = &registry["known_cycles"].as_array().unwrap()[0];
    let declared: BTreeSet<_> = known["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(cycle_members, declared);
    assert_eq!(known["new_members_forbidden"].as_bool(), Some(true));
    for field in ["reason", "containment", "removal"] {
        assert!(!known[field].as_str().unwrap().is_empty());
    }
}

#[test]
fn domain_types_are_isolated_from_runtime_transport_and_presentation() {
    for path in rust_files(&root().join("src/api")) {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !name.starts_with("types") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::client",
            "crate::config",
            "crate::daemon",
            "crate::ipc",
            "crate::opend",
            "crate::proto",
            "crate::transport",
            "crate::tui",
            "tokio::",
            "ratatui",
            "crossterm",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn tui_daemon_and_infrastructure_dependency_directions_are_enforced() {
    for path in rust_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::opend",
            "crate::proto",
            "crate::transport",
            "moo::opend",
            "moo::proto",
            "moo::transport",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
    for path in rust_files(&root().join("src/daemon")) {
        let source = fs::read_to_string(&path).unwrap();
        let production = source.split("#[cfg(test)]").next().unwrap_or(&source);
        for forbidden in ["crate::tui", "moo::tui", "ratatui", "crossterm"] {
            assert!(
                !production.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
    for family in ["config", "opend", "transport"] {
        for path in rust_files(&root().join(format!("src/{family}"))) {
            let source = fs::read_to_string(&path).unwrap();
            for forbidden in ["crate::daemon", "crate::ipc", "crate::tui"] {
                assert!(
                    !source.contains(forbidden),
                    "{} reverses dependency with {forbidden}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn ipc_contract_is_data_only_and_runtime_is_not_imported_by_daemon() {
    let message = fs::read_to_string(root().join("src/ipc/message.rs")).unwrap();
    for forbidden in [
        "tokio::",
        "crate::ipc::server",
        "crate::ipc::session",
        "crate::ipc::codec",
        "crate::opend",
        "crate::proto",
        "crate::transport",
        "crate::tui",
        "ratatui",
        "crossterm",
    ] {
        assert!(
            !message.contains(forbidden),
            "message contract contains {forbidden}"
        );
    }
    for path in rust_files(&root().join("src/daemon")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "ipc::server",
            "ipc::session",
            "ipc::codec",
            "ipc::frame",
            "ipc::handlers",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} imports IPC runtime {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn every_direct_external_dependency_has_owner_and_placement_policy() {
    let cargo: toml::Value =
        toml::from_str(&fs::read_to_string(root().join("Cargo.toml")).unwrap()).unwrap();
    let registry = registry();
    let registered: BTreeSet<_> = registry["external_dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    for section in ["dependencies", "build-dependencies"] {
        let Some(dependencies) = cargo.get(section).and_then(toml::Value::as_table) else {
            continue;
        };
        for name in dependencies.keys() {
            assert!(
                registered.contains(name.as_str()),
                "unregistered external dependency {name}"
            );
        }
    }
    for entry in registry["external_dependencies"].as_array().unwrap() {
        for field in ["owner", "purpose", "allowed_modules"] {
            assert!(
                entry.get(field).is_some(),
                "external dependency missing {field}: {entry:?}"
            );
        }
    }
}

#[test]
fn terminal_and_config_crates_stay_in_owned_module_families() {
    for path in rust_files(&root().join("src")) {
        let relative = path.strip_prefix(root()).unwrap().to_string_lossy();
        let source = fs::read_to_string(&path).unwrap();
        if source.contains("ratatui") || source.contains("crossterm") {
            assert!(
                relative.starts_with("src/tui/") || relative == "src/bin/moo-tui.rs",
                "terminal crate leaked to {relative}"
            );
        }
        if source.contains("toml::") {
            assert!(
                relative.starts_with("src/config/"),
                "toml crate leaked to {relative}"
            );
        }
        if source.contains("tracing_subscriber") {
            assert!(
                relative.starts_with("src/bin/"),
                "subscriber leaked to {relative}"
            );
        }
    }
}

#[test]
fn dependency_governance_is_integrated_into_phase_and_release_review() {
    let governance =
        fs::read_to_string(root().join("docs/architecture_dependency_governance.md")).unwrap();
    for marker in [
        "## Architectural layers",
        "## Dependency direction rules",
        "## Module ownership",
        "## Cycle governance",
        "## Coupling monitoring",
        "## External dependency placement",
        "## Dependency change review",
        "## Required phase report",
    ] {
        assert!(governance.contains(marker), "missing {marker}");
    }
    let phase = fs::read_to_string(root().join("docs/phase-template.md")).unwrap();
    assert!(phase.contains("## Architecture Dependency Impact"));
    let release = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(release.contains("architecture_dependency_governance_tests"));
}
