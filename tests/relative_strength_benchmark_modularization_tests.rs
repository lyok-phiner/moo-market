//! Category: Architecture + Governance.

use std::{collections::BTreeSet, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn public_items(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter(|line| !line.starts_with(char::is_whitespace))
        .filter_map(|line| {
            let line = line.trim_start();
            ["pub fn ", "pub struct ", "pub enum "]
                .into_iter()
                .find_map(|prefix| line.strip_prefix(prefix))
                .map(|rest| {
                    rest.split(|character: char| {
                        !(character.is_ascii_alphanumeric() || character == '_')
                    })
                    .next()
                    .unwrap()
                    .to_string()
                })
        })
        .collect()
}

#[test]
fn benchmark_facade_preserves_the_historical_public_surface() {
    let facade = fs::read_to_string(root().join("src/tui/relative_strength/benchmark.rs")).unwrap();
    for module in [
        "benchmark_config",
        "benchmark_validation",
        "benchmark_planner",
        "benchmark_series_cache",
    ] {
        assert!(
            facade.contains(&format!("pub use super::{module}::*;")),
            "facade missing {module}"
        );
    }
    let expected: BTreeSet<_> = [
        "BenchmarkConfig",
        "BenchmarkConfigError",
        "BenchmarkHistoryParams",
        "BenchmarkMembershipError",
        "BenchmarkMembershipState",
        "BenchmarkPayloadError",
        "BenchmarkReadySeries",
        "BenchmarkResolutionError",
        "BenchmarkRetryState",
        "BenchmarkSeriesCache",
        "BenchmarkSeriesEntry",
        "BenchmarkSeriesError",
        "BenchmarkSeriesStatus",
        "BenchmarkSource",
        "BenchmarkValidationError",
        "BenchmarkValidationStatus",
        "BenchmarkWaitingReason",
        "EtfMembershipView",
        "OverrideValidationResultKind",
        "PlannedSubjectBenchmark",
        "RequestDiff",
        "ResolvedBenchmark",
        "RsPlanInputIdentity",
        "RsRequestPlan",
        "RsRequestPlanningStatus",
        "ValidatedBenchmarkConfig",
        "benchmark_config_from_indicator",
        "compute_membership_version",
        "compute_plan_input_identity",
        "compute_validation_status",
        "plan_rs_requests",
        "resolve_benchmark",
        "security_key",
        "validate_benchmark_config",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let actual: BTreeSet<String> = [
        "benchmark_config.rs",
        "benchmark_validation.rs",
        "benchmark_planner.rs",
        "benchmark_series_cache.rs",
    ]
    .into_iter()
    .flat_map(|file| {
        public_items(
            &fs::read_to_string(root().join("src/tui/relative_strength").join(file)).unwrap(),
        )
    })
    .collect();
    assert_eq!(actual, expected);
}

#[test]
fn extracted_modules_are_private_cohesive_and_below_size_limit() {
    let mod_rs = fs::read_to_string(root().join("src/tui/relative_strength/mod.rs")).unwrap();
    let modules = [
        ("benchmark_config", 220),
        ("benchmark_validation", 340),
        ("benchmark_planner", 120),
        ("benchmark_series_cache", 210),
    ];
    for (module, cap) in modules {
        assert!(mod_rs.contains(&format!("mod {module};")));
        assert!(!mod_rs.contains(&format!("pub mod {module};")));
        let source =
            fs::read_to_string(root().join(format!("src/tui/relative_strength/{module}.rs")))
                .unwrap();
        assert!(source.lines().count() <= cap, "{module} exceeds cap {cap}");
        assert!(!source.contains("crate::daemon"));
        assert!(!source.contains("crate::opend"));
        assert!(!source.contains("crate::transport"));
        assert!(!source.contains("ratatui"));
    }
    assert!(
        fs::read_to_string(root().join("src/tui/relative_strength/benchmark.rs"))
            .unwrap()
            .lines()
            .count()
            <= 20
    );
}

#[test]
fn security_identity_hashes_generations_and_sorting_algorithms_are_preserved() {
    let config =
        fs::read_to_string(root().join("src/tui/relative_strength/benchmark_config.rs")).unwrap();
    assert!(config.contains("crate::api::helpers::format_symbol(s)"));
    assert!(config.contains("BTreeMap<String, Security>"));

    let validation =
        fs::read_to_string(root().join("src/tui/relative_strength/benchmark_validation.rs"))
            .unwrap();
    assert!(validation.contains("DefaultHasher::new()"));
    assert!(validation.contains("for m in members"));
    assert!(validation.contains("config_generation"));
    assert!(validation.contains("validation_generation"));

    let planner =
        fs::read_to_string(root().join("src/tui/relative_strength/benchmark_planner.rs")).unwrap();
    for marker in [
        "BTreeMap<Security, PlannedSubjectBenchmark>",
        "BTreeSet<Security>",
        "DefaultHasher::new()",
        "for s in subjects",
        "config_generation",
        "membership_version",
        "plan_generation",
    ] {
        assert!(planner.contains(marker), "planner missing {marker}");
    }

    let cache =
        fs::read_to_string(root().join("src/tui/relative_strength/benchmark_series_cache.rs"))
            .unwrap();
    for marker in [
        "BTreeMap<Security, BenchmarkSeriesEntry>",
        "request_generation.wrapping_add(1).max(1)",
        "self.params.hash(&mut h)",
        "h.finish() == params_hash",
    ] {
        assert!(cache.contains(marker), "cache missing {marker}");
    }
}

#[test]
fn tests_follow_their_owned_responsibilities() {
    let mod_rs = fs::read_to_string(root().join("src/tui/relative_strength/mod.rs")).unwrap();
    for module in [
        "benchmark_config_tests",
        "benchmark_validation_tests",
        "benchmark_planner_tests",
        "benchmark_series_cache_tests",
    ] {
        assert!(mod_rs.contains(&format!("mod {module};")));
        let path = root().join(format!("src/tui/relative_strength/{module}.rs"));
        assert!(path.is_file());
        assert!(fs::read_to_string(path).unwrap().contains("#[test]"));
    }
}

#[test]
fn phase_023_updates_modularity_and_roadmap_evidence() {
    let modularity =
        fs::read_to_string(root().join("docs/architecture_modularity_registry.toml")).unwrap();
    for marker in [
        "[phase_023_after]",
        "oversized_production_files = 17",
        "[[completed_modularizations]]",
        "public_exports_before = 34",
        "public_exports_after = 34",
    ] {
        assert!(
            modularity.contains(marker),
            "missing modularity marker {marker}"
        );
    }
    let roadmap =
        fs::read_to_string(root().join("docs/architecture_modernization_registry.toml")).unwrap();
    assert!(roadmap.contains("[[completed_candidates]]"));
    assert!(roadmap.contains("completed_phase = 23"));
    assert!(roadmap.contains("path = \"src/ipc/handlers.rs\""));
}

#[test]
fn no_dependency_state_or_ipc_authority_moves_into_extracted_modules() {
    for file in [
        "benchmark_config.rs",
        "benchmark_validation.rs",
        "benchmark_planner.rs",
        "benchmark_series_cache.rs",
    ] {
        let source =
            fs::read_to_string(root().join("src/tui/relative_strength").join(file)).unwrap();
        for forbidden in [
            "crate::daemon",
            "crate::ipc::IpcRequest",
            "crate::ipc::IpcResponse",
            "crate::opend",
            "crate::proto",
            "crate::transport",
            "tokio::spawn",
        ] {
            assert!(!source.contains(forbidden), "{file} contains {forbidden}");
        }
    }
    let dependency =
        fs::read_to_string(root().join("docs/architecture_dependency_registry.toml")).unwrap();
    assert!(dependency.contains("src/tui/relative_strength/**"));
    assert!(dependency.contains("owner = \"relative-strength feature maintainers\""));
}
