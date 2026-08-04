//! 000S.20 — resident-manifest capability migration governance.

use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry() -> String {
    fs::read_to_string(root().join("docs/architecture/capability_registry.toml")).unwrap()
}

#[test]
fn resident_manifest_handler_has_no_daemon_service_parameter() {
    let handler = fs::read_to_string(
        root().join("crates/moo-daemon-core/src/ipc/handlers_resident_manifest.rs"),
    )
    .unwrap();
    assert!(handler.contains("&dyn ResidentManifestCapability"));
    assert!(!handler.contains("&DaemonService"));
    assert!(!handler.contains("service: &"));
    assert!(!handler.contains("service.resident_manifest_snapshot"));
}

#[test]
fn resident_manifest_handler_uses_only_resident_manifest_capability() {
    let handler = fs::read_to_string(
        root().join("crates/moo-daemon-core/src/ipc/handlers_resident_manifest.rs"),
    )
    .unwrap();
    assert!(handler.contains("manifest_capability"));
    assert!(handler.contains("resident_manifest_snapshot(after_sequence)"));
    assert!(handler.contains(".await"));
    assert!(!handler.contains("watchlist"));
    assert!(!handler.contains("subscription"));
}

#[test]
fn resident_manifest_capability_uses_registered_contracts() {
    let capability =
        fs::read_to_string(root().join("crates/moo-market-data-service/src/capabilities.rs"))
            .unwrap();
    assert!(capability.contains("ResidentManifest"));
    assert!(capability.contains("ResidentReplay"));
    assert!(capability.contains("CanonicalProductPayload"));
    assert!(!capability.contains("DaemonService"));
}

#[test]
fn resident_manifest_capability_is_registered_as_implemented() {
    let registry = registry();
    assert!(registry.contains("name = \"ResidentManifestCapability\""));
    assert!(registry.contains("status = \"implemented\""));
}

#[test]
fn planned_capabilities_became_implemented() {
    // 000S.20 established the registry with one implemented capability; the
    // remaining clusters were completed across 000S.21-000S.27 (checkpoint
    // 000S.28 verifies the final state).
    let registry = registry();
    for name in [
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "MarketDataViewsCapability",
        "TimelineProviderCapability",
        "WatchlistCapability",
        "WarmBootstrapCapability",
        "IndustryMarketCapability",
    ] {
        let idx = registry.find(&format!("name = \"{name}\"")).unwrap();
        let block = &registry[idx..];
        assert!(
            block.contains("status = \"implemented\""),
            "{name} must be implemented after 000S.27"
        );
        assert!(
            !block.contains("status = \"planned\""),
            "{name} must not remain planned"
        );
    }
}

#[test]
fn resident_manifest_response_is_unchanged() {
    // The handler still returns the same WarmBootstrapPilot-shaped response
    // through send_response with the same request_id and ProductCapability gate.
    let handler = fs::read_to_string(
        root().join("crates/moo-daemon-core/src/ipc/handlers_resident_manifest.rs"),
    )
    .unwrap();
    assert!(handler.contains("record_negotiation"));
    assert!(handler.contains("ResidentManifestSnapshot"));
    assert!(handler.contains("ResidentManifestSnapshotUnavailable"));
    assert!(handler.contains("Product capability V1 is required"));
}

#[test]
fn daemon_service_implements_capability_as_thin_adapter() {
    let adapter =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/capability_adapters.rs"))
            .unwrap();
    assert!(adapter
        .contains("impl moo_market_data_service::ResidentManifestCapability for DaemonService"));
}

#[test]
fn focused_plan_excludes_other_handler_clusters() {
    // The migration touched only the resident-manifest handler and its dispatch arm.
    let dispatch =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers.rs")).unwrap();
    assert!(
        dispatch.contains("service as &dyn moo_market_data_service::ResidentManifestCapability")
    );
    // No other handler signature changed (they still take &DaemonService).
    let feed_views =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_feed_views.rs"))
            .unwrap();
    assert!(feed_views.contains("service: &DaemonService"));
}
