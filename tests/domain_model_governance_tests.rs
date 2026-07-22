//! Category: Governance.

use std::{collections::BTreeSet, fs, path::Path, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry() -> String {
    fs::read_to_string(root().join("docs/domain_model_registry.toml")).unwrap()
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

fn public_api_models() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut source_paths = rust_files(&root().join("src/api"));
    source_paths.extend(rust_files(&root().join("crates/moo-domain/src")));
    for path in source_paths {
        let file = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !file.starts_with("types") {
            continue;
        }
        let source = fs::read_to_string(path).unwrap();
        for line in source.lines() {
            let line = line.trim();
            for prefix in ["pub struct ", "pub enum "] {
                if let Some(rest) = line.strip_prefix(prefix) {
                    let name = rest
                        .split(|character: char| {
                            character == '{' || character == '(' || character.is_whitespace()
                        })
                        .next()
                        .unwrap();
                    names.insert(name.to_string());
                }
            }
        }
    }
    names
}

fn registered_model_names() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut in_model = false;
    for line in registry().lines() {
        let line = line.trim();
        if line.starts_with("[[") {
            in_model = line == "[[models]]";
        } else if in_model {
            if let Some(value) = line.strip_prefix("name = \"") {
                names.insert(value.trim_end_matches('"').to_string());
            }
        }
    }
    names
}

#[test]
fn domain_model_registry_covers_all_public_api_models() {
    assert_eq!(public_api_models(), registered_model_names());
}

#[test]
fn registry_models_declare_class_owner_module_and_rules() {
    let registry = registry();
    assert!(registry.contains("model_version = 1"));
    assert!(registry.contains("evolution_policy = \"coordinated\""));
    for block in registry.split("[[models]]").skip(1) {
        let block = block.split("[[").next().unwrap();
        for field in ["name = ", "class = ", "owner = ", "module = ", "rules = "] {
            assert!(
                block.contains(field),
                "model block missing {field}: {block}"
            );
        }
    }
}

#[test]
fn business_rule_services_are_registered_with_single_owners() {
    let registry = registry();
    for service in [
        "BasicQuoteCalculation",
        "MarketSnapshotQuoteCalculation",
        "ConstituentClassification",
        "WatchlistSymbolNormalization",
        "MarketSessionPolicy",
        "FeedLeasePolicy",
        "RefreshDiffClassification",
        "IndustryDirectionalRanking",
        "RelativeStrengthCalculation",
        "RelativeStrengthBenchmarkResolution",
        "MarketBreadthPresentationDerivation",
        "PeriodRankMovementDerivation",
        "EtfPresentationRanking",
    ] {
        assert_eq!(
            registry.matches(&format!("name = \"{service}\"")).count(),
            1,
            "service {service} must have one owner"
        );
    }
}

#[test]
fn quote_calculation_is_owned_by_domain_entities() {
    let quote = moo::BasicQuote {
        security: moo::Security::new(moo::Market::Us, "AAPL"),
        name: None,
        is_suspended: false,
        cur_price: 110.0,
        last_close_price: 100.0,
        open_price: 100.0,
        high_price: 110.0,
        low_price: 99.0,
        volume: 1,
        turnover: 1.0,
        turnover_rate: 0.0,
        amplitude: 0.0,
        update_time: None,
        update_timestamp: None,
    };
    assert_eq!(quote.change(), 10.0);
    assert_eq!(quote.change_percent(), Some(10.0));

    let snapshot = moo::MarketSnapshotQuote {
        security: quote.security.clone(),
        name: None,
        update_time: None,
        last_price: Some(110.0),
        open_price: None,
        high_price: None,
        low_price: None,
        prev_close_price: Some(100.0),
        volume: None,
        turnover: None,
        plate_valid: false,
        plate_raise_count: None,
        plate_fall_count: None,
        plate_equal_count: None,
    };
    assert_eq!(snapshot.usable_last_price(), Some(110.0));
    assert_eq!(snapshot.change(), Some(10.0));
    assert_eq!(snapshot.change_percent(), Some(10.0));
}

#[test]
fn quote_domain_methods_reject_invalid_percentage_inputs() {
    let mut snapshot = moo::MarketSnapshotQuote {
        security: moo::Security::new(moo::Market::Us, "AAPL"),
        name: None,
        update_time: None,
        last_price: Some(f64::NAN),
        open_price: None,
        high_price: None,
        low_price: None,
        prev_close_price: Some(100.0),
        volume: None,
        turnover: None,
        plate_valid: false,
        plate_raise_count: None,
        plate_fall_count: None,
        plate_equal_count: None,
    };
    assert_eq!(snapshot.usable_last_price(), None);
    assert_eq!(snapshot.change_percent(), None);
    snapshot.last_price = Some(100.0);
    snapshot.prev_close_price = Some(0.0);
    assert_eq!(snapshot.change(), None);
    assert_eq!(snapshot.change_percent(), None);
}

#[test]
fn quote_formula_is_not_duplicated_outside_domain_owner() {
    let owner = root().join("src/api/types_quotes.rs");
    for area in ["src/daemon", "src/tui", "src/ipc"] {
        for path in rust_files(&root().join(area)) {
            if path == owner {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            for forbidden in [
                "cur_price - quote.last_close_price",
                "quote.cur_price - quote.last_close_price",
                "(last - prev) / prev * 100.0",
                "change_value / prev_close * 100.0",
                "change_value / previous * 100.0",
            ] {
                assert!(
                    !source.contains(forbidden),
                    "{} duplicates quote rule {forbidden}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn ipc_dtos_contain_no_business_rule_implementations() {
    let source = fs::read_to_string(root().join("src/ipc/message.rs")).unwrap();
    for forbidden in [
        "impl BasicQuote",
        "impl MarketSnapshotQuote",
        "fn calculate_",
        "fn classify_",
        "fn compute_",
        "fn normalize_",
        "fn rank_",
        "fn validate_",
        "sort_by(",
        "total_cmp(",
    ] {
        assert!(!source.contains(forbidden), "IPC DTO owns {forbidden}");
    }
}

#[test]
fn renderers_contain_no_authoritative_business_calculations() {
    for path in rust_files(&root().join("src/tui")) {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !name.starts_with("render") || name.ends_with("_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "last_close_price * 100.0",
            "prev_close_price * 100.0",
            "rolling_relative_strength(",
            "relative_strength(",
            "classify_constituents(",
            "rank_directional(",
            "compute_refresh_diff(",
            "MarketSessionPolicy",
            "FeedLeaseTable",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains business calculation {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn domain_services_do_not_depend_on_ipc_or_rendering() {
    for path in [
        "src/api/types_quotes.rs",
        "src/api/types_us_industry.rs",
        "src/api/helpers.rs",
        "src/daemon/runtime_policy.rs",
        "src/daemon/feed_lease.rs",
        "src/daemon/service_types.rs",
        "src/daemon/us_industry_monitor.rs",
        "src/tui/relative_strength/calculator.rs",
        "src/tui/relative_strength/benchmark.rs",
    ] {
        let source = fs::read_to_string(root().join(path)).unwrap();
        for forbidden in [
            "IpcRequest",
            "IpcResponse",
            "ratatui",
            "crossterm",
            "Frame<'",
        ] {
            assert!(!source.contains(forbidden), "{path} depends on {forbidden}");
        }
    }
}

#[test]
fn model_evolution_policy_covers_semantic_and_wire_changes() {
    let governance = fs::read_to_string(root().join("docs/domain_model_governance.md")).unwrap();
    for marker in [
        "Identity, equality, ordering, validation, or calculation change",
        "Domain-semantic breaking",
        "Serialized optional field with safe default",
        "Coordinated breaking",
        "migration/rollback",
        "docs/ipc_contract_governance.md",
    ] {
        assert!(
            governance.contains(marker),
            "missing evolution rule {marker}"
        );
    }
}

#[test]
fn domain_governance_defines_entity_dto_and_service_boundaries() {
    let governance = fs::read_to_string(root().join("docs/domain_model_governance.md")).unwrap();
    for marker in [
        "| ValueObject |",
        "| Entity |",
        "| DTO |",
        "| DomainService |",
        "| PolicyService |",
        "| FeatureDomainService |",
        "| PresentationService |",
        "## Entity / DTO boundary",
        "## Shared calculation rules",
        "## Duplicate business logic detection",
        "## Required phase report",
    ] {
        assert!(
            governance.contains(marker),
            "missing governance marker {marker}"
        );
    }
}
