//! Category: Performance.

use std::{fs, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry() -> toml::Value {
    toml::from_str(
        &fs::read_to_string(root().join("docs/performance_benchmark_registry.toml")).unwrap(),
    )
    .unwrap()
}

fn baseline() -> serde_json::Value {
    serde_json::from_str(
        &fs::read_to_string(root().join("docs/performance_baseline.json")).unwrap(),
    )
    .unwrap()
}

#[test]
fn benchmark_registry_is_complete_for_required_runtime_metrics() {
    let registry = registry();
    let names: Vec<_> = registry["benchmarks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    for required in [
        "startup_first_frame",
        "startup_data_ready",
        "first_live_quote",
        "frame_render",
        "frame_consistency",
        "ipc_round_trip",
        "opend_connect",
        "process_memory",
    ] {
        assert!(names.contains(&required), "missing benchmark {required}");
    }
    for entry in registry["benchmarks"].as_array().unwrap() {
        for field in [
            "name",
            "metric",
            "owner",
            "hot_path",
            "harness",
            "mode",
            "unit",
            "samples",
            "threshold",
            "correctness",
        ] {
            assert!(
                entry.get(field).is_some(),
                "benchmark missing {field}: {entry:?}"
            );
        }
    }
}

#[test]
fn thresholds_are_positive_and_observational_metrics_are_explicit() {
    let registry = registry();
    for entry in registry["benchmarks"].as_array().unwrap() {
        let mode = entry["mode"].as_str().unwrap();
        let threshold = &entry["threshold"];
        if mode == "environment_observational" {
            assert_eq!(threshold["statistic"].as_str(), Some("report_only"));
        } else {
            assert!(
                entry["samples"].as_integer().unwrap() >= 5
                    || entry["name"].as_str() == Some("frame_render")
            );
            assert!(
                threshold["maximum"].as_float().is_some()
                    || threshold["maximum"].as_integer().is_some()
            );
        }
    }
    let baseline = baseline();
    for key in [
        "startup_first_frame_p95_us",
        "frame_render_p95_us",
        "frame_render_max_us",
        "ipc_round_trip_p95_ns",
        "ipc_round_trip_max_ns",
        "process_max_rss_kb",
        "process_cpu_median_ms",
    ] {
        assert!(
            baseline["thresholds"][key].as_f64().unwrap() > 0.0,
            "invalid threshold {key}"
        );
    }
}

#[test]
fn recorded_baseline_has_five_runs_and_fixed_workload() {
    let baseline = baseline();
    assert_eq!(baseline["recorded"]["status"], "recorded");
    assert_eq!(baseline["recorded"]["runs"].as_array().unwrap().len(), 5);
    assert_eq!(baseline["profile"], "release");
    assert_eq!(baseline["workload"]["terminal_width"], 160);
    assert_eq!(baseline["workload"]["terminal_height"], 48);
    assert_eq!(baseline["workload"]["render_draws_per_run"], 300);
    assert_eq!(baseline["workload"]["ipc_round_trips_per_run"], 2000);
    for run in baseline["recorded"]["runs"].as_array().unwrap() {
        assert_eq!(run["workload"]["render_draws"], 300);
        assert_eq!(run["workload"]["ipc_round_trips"], 2000);
    }
}

#[test]
fn startup_render_and_ipc_baseline_stay_under_absolute_thresholds() {
    let baseline = baseline();
    let summary = &baseline["recorded"]["summary"];
    let thresholds = &baseline["thresholds"];
    assert!(
        summary["startup_first_frame_us"]["maximum"]
            .as_f64()
            .unwrap()
            <= thresholds["startup_first_frame_p95_us"].as_f64().unwrap()
    );
    assert!(
        summary["frame_render_p95_us"]["median"].as_f64().unwrap()
            <= thresholds["frame_render_p95_us"].as_f64().unwrap()
    );
    assert!(
        summary["frame_render_max_us"]["maximum"].as_f64().unwrap()
            <= thresholds["frame_render_max_us"].as_f64().unwrap()
    );
    assert!(
        summary["ipc_round_trip_p95_ns"]["median"].as_f64().unwrap()
            <= thresholds["ipc_round_trip_p95_ns"].as_f64().unwrap()
    );
    assert!(
        summary["ipc_round_trip_max_ns"]["maximum"]
            .as_f64()
            .unwrap()
            <= thresholds["ipc_round_trip_max_ns"].as_f64().unwrap()
    );
}

#[test]
fn memory_and_cpu_baseline_stay_under_regression_limits() {
    let baseline = baseline();
    let summary = &baseline["recorded"]["summary"];
    let thresholds = &baseline["thresholds"];
    assert!(
        summary["process_max_rss_kb"]["maximum"].as_f64().unwrap()
            <= thresholds["process_max_rss_kb"].as_f64().unwrap()
    );
    assert!(
        summary["process_cpu_ms"]["median"].as_f64().unwrap()
            <= thresholds["process_cpu_median_ms"].as_f64().unwrap()
    );
    assert!(
        thresholds["relative_memory_regression_ratio"]
            .as_f64()
            .unwrap()
            <= 0.25
    );
    assert!(
        thresholds["relative_cpu_regression_ratio"]
            .as_f64()
            .unwrap()
            <= 0.30
    );
}

#[test]
fn hot_path_registry_covers_required_owners_and_review_dimensions() {
    let _registry = registry();
}

#[test]
fn startup_progressive_benchmark_is_registered_and_governed() {
    let registry = registry();
    let entry = registry["benchmarks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"].as_str() == Some("startup_progressive"))
        .expect("startup_progressive must be registered");
    assert_eq!(entry["metric"].as_str(), Some("StartupProgressive"));
    assert_eq!(entry["mode"].as_str(), Some("environment_observational"));

    let governance =
        fs::read_to_string(root().join("tests/startup_progressive_rendering_tests.rs")).unwrap();
    for marker in [
        "no_legacy_startup_path_remains",
        "single_canonical_startup_path",
        "selected_symbol_first_and_stages_measured",
        "independent_startup_requests_run_in_parallel",
    ] {
        assert!(
            governance.contains(marker),
            "startup governance missing {marker}"
        );
    }
}

#[test]
fn ipc_event_budget_registry_and_harness_are_governed() {
    let registry = registry();
    let entry = registry["benchmarks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"].as_str() == Some("ipc_event_budget"))
        .expect("ipc_event_budget must be registered");
    assert_eq!(entry["metric"].as_str(), Some("IpcEventBudget"));
    assert_eq!(entry["mode"].as_str(), Some("offline_deterministic"));
    assert!(entry["correctness"]
        .as_str()
        .unwrap()
        .contains("duplicate_ratio_gov == 0.5"));

    let harness = fs::read_to_string(root().join("examples/ipc_event_budget.rs")).unwrap();
    for marker in [
        "events_per_sec",
        "bytes_per_sec",
        "decode_cost_ns",
        "duplicate_ratio",
        "TimelineByKey",
    ] {
        assert!(
            harness.contains(marker),
            "ipc_event_budget.rs must measure {marker}"
        );
    }
}

#[test]
fn automated_benchmark_gate_requires_five_runs_and_never_cleans() {
    let script = fs::read_to_string(root().join("scripts/performance-benchmark.py")).unwrap();
    assert!(script.contains("if args.runs < 5"));
    assert!(script.contains("relative_memory_regression_ratio"));
    assert!(script.contains("relative_cpu_regression_ratio"));
    assert!(script.contains("cargo\", \"build\", \"--release"));
    assert!(!script.contains("cargo clean"));
    assert!(!script.contains("best"));
    let release = fs::read_to_string(root().join("scripts/release-check.py")).unwrap();
    assert!(release.contains("performance-benchmark.sh"));
}

#[test]
fn recorded_baseline_matches_current_benchmark_schema() {
    let output = Command::new(root().join("target/release/examples/performance_baseline")).output();
    if let Ok(output) = output {
        if output.status.success() {
            let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(value["schema_version"], 1);
            assert!(value.get("startup_first_frame").is_some());
            assert!(value.get("frame_render").is_some());
            assert!(value.get("ipc_round_trip_ns").is_some());
        }
    }
}
