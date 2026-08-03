mod support;

use std::{collections::HashMap, fs};

use support::repository_metadata::{discover_timeline_constructors, load, load_registry};

#[test]
fn metadata_schema_is_complete() {
    let document = load();
    assert!(!document.specifications.is_empty());
    assert!(!document.symbols.is_empty());
    for symbol in document.symbols {
        assert!(!symbol.id.is_empty());
        assert!(!symbol.symbol.is_empty());
        assert!(!symbol.owner.is_empty());
        assert!(!symbol.authority.is_empty());
        assert!(!symbol.specification.is_empty());
        assert!(!symbol.introduced_phase.is_empty());
        assert!(matches!(symbol.status.as_str(), "active" | "deprecated"));
        assert_eq!(symbol.test_only, !symbol.production);
    }
}

#[test]
fn every_registry_entry_references_metadata() {
    let root = support::repository_metadata::root();
    let registry: toml::Value = toml::from_str(
        &fs::read_to_string(root.join("design/timeline_ownership_registry.toml")).unwrap(),
    )
    .unwrap();
    let document = load();
    let ids: HashMap<_, _> = document.symbols.iter().map(|s| (&s.id, s)).collect();
    for entry in registry["constructors"].as_array().unwrap() {
        let id = entry["metadata_id"].as_str().unwrap();
        let metadata = ids
            .get(&id.to_owned())
            .expect("registry metadata_id must resolve");
        assert_eq!(entry["path"].as_str().unwrap(), metadata.path);
        assert_eq!(entry["symbol"].as_str().unwrap(), metadata.symbol);
    }
}

#[test]
fn metadata_owners_and_active_authorities_are_unique() {
    let document = load();
    let mut owners = HashMap::new();
    let mut authorities = HashMap::new();
    for symbol in document.symbols.iter().filter(|s| s.status == "active") {
        if symbol.authority != "TestSupport"
            && symbol.authority != "TestSupportTui"
            && symbol.authority != "TestSupportTuiLive"
            && symbol.authority != "TestSupportIntegration"
            && symbol.authority != "LegacyReference"
            && symbol.authority != "TestSupportEquivalence"
            && symbol.authority != "TestSupportAggregateIpc"
        {
            assert!(
                owners.insert(&symbol.owner, &symbol.id).is_none(),
                "duplicate owner"
            );
        }
        if symbol.authority == "HistoricalBaseline" {
            assert!(
                authorities.insert(&symbol.authority, &symbol.id).is_none(),
                "duplicate active historical authority"
            );
        }
    }
}

#[test]
fn replacement_graph_is_valid() {
    let document = load();
    let ids: HashMap<_, _> = document.symbols.iter().map(|s| (&s.id, s)).collect();
    for symbol in &document.symbols {
        if !symbol.replacement.is_empty() {
            assert!(ids.contains_key(&symbol.replacement));
            assert_ne!(symbol.id, symbol.replacement);
        }
    }
}

#[test]
fn registry_entries_are_metadata_driven() {
    let document = load();
    let metadata_ids: HashMap<_, _> = document.symbols.iter().map(|s| (&s.id, s)).collect();
    for entry in load_registry() {
        let metadata = metadata_ids
            .get(&entry.metadata_id)
            .expect("registry entry must reference metadata");
        assert_eq!(entry.path, metadata.path);
        assert_eq!(entry.symbol, metadata.symbol);
        assert_eq!(entry.production, metadata.production);
    }
}

#[test]
fn discovered_constructors_are_covered_by_registry_metadata() {
    let document = load();
    let registry = load_registry();
    let registered_paths: Vec<_> = registry.iter().map(|entry| entry.path.as_str()).collect();
    let unregistered: Vec<_> = discover_timeline_constructors()
        .into_iter()
        .filter(|site| {
            let path = site.split(':').next().unwrap();
            !registered_paths.contains(&path)
                && path != "tests/repository_metadata.rs"
                && path != "tests/integration/timeline/daemon_timeline_tests.rs"
                && path != "tests/integration/timeline/timeline_architecture_governance.rs"
                && path != "tests/support/repository_metadata.rs"
                && path != "crates/moo-daemon-core/tests/support/repository_metadata.rs"
                && !path.starts_with("crates/moo-daemon-core/tests/integration/timeline/")
                && !path.starts_with("crates/moo-daemon-core/tests/support/")
        })
        .collect();
    assert!(
        unregistered.is_empty(),
        "unregistered TimelinePointView constructors: {unregistered:?}; metadata symbols: {}",
        document.symbols.len()
    );
}

#[test]
fn active_historical_authority_is_unique_in_metadata_and_registry() {
    let document = load();
    let registry = load_registry();
    assert_eq!(
        document
            .symbols
            .iter()
            .filter(|symbol| symbol.status == "active" && symbol.authority == "HistoricalBaseline")
            .count(),
        1
    );
    assert_eq!(
        registry
            .iter()
            .filter(|entry| entry.classification == "authoritative_historical_baseline_normalizer")
            .count(),
        1
    );
}

#[test]
fn metadata_has_no_orphans() {
    let document = load();
    let registry = load_registry();
    let referenced: HashMap<_, _> = registry
        .iter()
        .map(|entry| (entry.metadata_id.as_str(), true))
        .collect();
    let orphaned: Vec<_> = document
        .symbols
        .iter()
        .filter(|symbol| !referenced.contains_key(symbol.id.as_str()))
        .map(|symbol| symbol.id.as_str())
        .collect();
    assert!(orphaned.is_empty(), "orphan metadata entries: {orphaned:?}");
}

#[test]
fn registry_has_no_orphans() {
    let document = load();
    let ids: HashMap<_, _> = document
        .symbols
        .iter()
        .map(|symbol| (symbol.id.as_str(), true))
        .collect();
    let registry = load_registry();
    let orphaned: Vec<_> = registry
        .iter()
        .filter(|entry| !ids.contains_key(entry.metadata_id.as_str()))
        .map(|entry| entry.metadata_id.as_str())
        .collect();
    assert!(orphaned.is_empty(), "orphan registry entries: {orphaned:?}");
}

#[test]
fn specification_names_resolve_and_flags_are_consistent() {
    let root = support::repository_metadata::root();
    let document = load();
    for symbol in document.symbols {
        let path = document.specifications.get(&symbol.specification).unwrap();
        let resolved = root.join(path);
        assert!(
            resolved.is_file()
                || root
                    .parent()
                    .is_some_and(|parent| parent.join(path).is_file()),
            "missing specification: {path}"
        );
        assert_eq!(symbol.test_only, !symbol.production);
    }
}
