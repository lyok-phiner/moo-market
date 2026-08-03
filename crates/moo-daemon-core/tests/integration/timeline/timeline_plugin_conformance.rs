#[path = "../../support/mod.rs"]
mod support;

use std::{fs, path::Path};
use support::aos_kernel::{load_aos_kernel, repo_root, validate_aos_kernel};

fn timeline(kernel: &support::aos_kernel::AosKernel) -> &support::aos_kernel::PluginRecord {
    kernel
        .plugins
        .iter()
        .find(|p| p.id == "plugin.timeline")
        .unwrap()
}

#[test]
fn timeline_plugin_contract_is_complete() {
    let root = repo_root();
    let kernel = load_aos_kernel(&root).unwrap();
    let plugin = timeline(&kernel);
    assert_eq!(plugin.status, "accepted");
    assert_eq!(plugin.charter_specification, "spec.timeline.plugin-charter");
    assert!(!plugin.behavioral_specifications.is_empty());
    assert_eq!(
        plugin.authorities,
        ["authority.timeline.historical-baseline"]
    );
    assert_eq!(plugin.registries.len(), 2);
    assert_eq!(plugin.scanners, ["scanner.timeline.constructor"]);
    assert_eq!(plugin.baselines, ["baseline.timeline.historical"]);
    assert_eq!(plugin.gates.len(), 8);
    assert!(!plugin.reference_plugin);
    assert!(plugin.excluded_scope.iter().any(|x| x.contains("renderer")));
    assert!(root
        .join("../design/TIMELINE-BEHAVIORAL-SPECIFICATION-v1.0.md")
        .is_file());
}

#[test]
fn timeline_authority_and_registry_scanner_links_are_complete() {
    let root = repo_root();
    let kernel = load_aos_kernel(&root).unwrap();
    let authority = kernel
        .authorities
        .iter()
        .find(|a| a.id == "authority.timeline.historical-baseline")
        .unwrap();
    assert_eq!(authority.plugin, "plugin.timeline");
    assert_eq!(authority.specification, "spec.timeline.behavior");
    assert_eq!(
        authority.implementation_symbols,
        ["normalize_timeline_bars"]
    );
    assert!(root.join("src/timeline_normalization.rs").is_file());
    let scanner = kernel
        .scanners
        .iter()
        .find(|s| s.id == "scanner.timeline.constructor")
        .unwrap();
    assert_eq!(scanner.plugin, "plugin.timeline");
    assert_eq!(scanner.output_order, "stable");
    for registry_id in &scanner.validates_registries {
        assert!(kernel.registries.iter().any(|r| &r.id == registry_id));
    }
    assert!(kernel
        .registries
        .iter()
        .filter(|r| r.plugin == "plugin.timeline")
        .all(|r| Path::new(&root.join(&r.path)).is_file()));
}

#[test]
fn timeline_runtime_isolation_and_equivalence_evidence_exist() {
    let root = repo_root();
    let production = [
        "src/timeline_normalization.rs",
        "crates/moo-daemon-core/src/daemon/service_market_data_candles.rs",
        "crates/moo-domain/src/timeline.rs",
    ];
    for relative in production {
        assert!(
            root.join(relative).is_file(),
            "missing runtime component {relative}"
        );
    }
    let daemon = fs::read_to_string(
        root.join("crates/moo-daemon-core/src/daemon/service_market_data_candles.rs"),
    )
    .unwrap();
    assert!(daemon.contains("normalize_timeline_bars"));
    assert!(!daemon.contains("Qot_GetRT"));
    assert!(!daemon.contains("Qot_UpdateRT"));
    for test in [
        "crates/moo-daemon-core/tests/integration/timeline/timeline_equivalence.rs",
        "crates/moo-daemon-core/tests/integration/timeline/timeline_baseline_orchestration.rs",
        "crates/moo-daemon-core/tests/integration/timeline/timeline_aggregate_ipc_equivalence.rs",
        "crates/moo-daemon-core/tests/support/timeline_legacy_reference.rs",
    ] {
        assert!(
            root.join(test).is_file(),
            "missing conformance evidence {test}"
        );
    }
}

#[test]
fn timeline_plugin_kernel_references_validate() {
    let root = repo_root();
    let kernel = load_aos_kernel(&root).unwrap();
    let errors = validate_aos_kernel(&root, &kernel);
    assert!(errors.is_empty(), "AOS conformance errors: {errors:#?}");
}
