//! 000S.21 — status/health capability migration governance.

use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn registry() -> String {
    fs::read_to_string(root().join("docs/architecture/capability_registry.toml")).unwrap()
}

fn capability_block(name: &str) -> String {
    let registry = registry();
    let idx = registry
        .find(&format!("[[capabilities]]\nname = \"{name}\""))
        .unwrap();
    let rest = &registry[idx..];
    let end = rest.find("\n[[capabilities]]").unwrap_or(rest.len());
    rest[..end].to_string()
}

#[test]
fn status_handler_has_no_daemon_service_parameter() {
    let handler =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_status.rs"))
            .unwrap();
    assert!(handler.contains("&dyn StatusHealthCapability"));
    assert!(!handler.contains("&DaemonService"));
}

#[test]
fn status_handler_uses_only_status_health_capability() {
    let handler =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_status.rs"))
            .unwrap();
    assert!(handler.contains("status_capability.status().await"));
    assert!(!handler.contains("watchlist"));
    assert!(!handler.contains("subscription"));
}

#[test]
fn status_health_capability_uses_registered_contracts() {
    let capability =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/capabilities.rs"))
            .unwrap();
    // Slice the StatusHealthCapability trait only; later phases added
    // sibling traits (WatchlistCapability etc.) to the same file.
    let start = capability.find("pub trait StatusHealthCapability").unwrap();
    let end = capability.find("pub trait WatchlistCapability").unwrap();
    let status = &capability[start..end];
    assert!(status.contains("DaemonStatus"));
    assert!(!status.contains("WatchlistMembershipPublication"));
}

#[test]
fn status_health_capability_is_registered_as_implemented() {
    let block = capability_block("StatusHealthCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.21\""));
    assert!(block.contains("methods = [\"status\"]"));
}

#[test]
fn resident_manifest_capability_remains_implemented() {
    let block = capability_block("ResidentManifestCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.20\""));
}

#[test]
fn unmigrated_capabilities_became_implemented() {
    // 000S.21 freeze ended with 000S.27; the checkpoint verifies all
    // capabilities are implemented.
    for name in [
        "SubscriptionControlCapability",
        "MarketDataViewsCapability",
        "TimelineProviderCapability",
        "WatchlistCapability",
        "WarmBootstrapCapability",
        "IndustryMarketCapability",
    ] {
        assert!(
            capability_block(name).contains("status = \"implemented\""),
            "{name} must be implemented after 000S.27"
        );
    }
}

#[test]
fn status_response_is_unchanged() {
    let handler =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_status.rs"))
            .unwrap();
    assert!(handler.contains("IpcResponse::Status"));
    assert!(handler.contains("request_id"));
}

#[test]
fn request_accounting_stays_at_dispatch() {
    // record_ipc_request is dispatch-level accounting (option B), not part of
    // the status capability or handler.
    let dispatch =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers.rs")).unwrap();
    assert!(dispatch.contains("service.record_ipc_request().await"));
    let capability =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/capabilities.rs"))
            .unwrap();
    assert!(!capability.contains("fn record_ipc_request"));
}

#[test]
fn implemented_capabilities_have_complete_provenance() {
    for name in ["ResidentManifestCapability", "StatusHealthCapability"] {
        let block = capability_block(name);
        for field in [
            "migration_phase =",
            "implementation_commit =",
            "implemented_date =",
            "evidence_report =",
        ] {
            assert!(block.contains(field), "{name} missing {field}");
        }
        let commit = block
            .lines()
            .find(|l| l.starts_with("implementation_commit ="))
            .unwrap();
        assert!(
            !commit.contains("PENDING_COMMIT"),
            "{name} has placeholder commit: {commit}"
        );
        assert!(
            !commit.contains('"') || commit.trim().ends_with('"'),
            "{name} commit must be a quoted hash"
        );
    }
}

#[test]
fn focused_plan_excludes_other_handler_clusters() {
    let feed_views =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_feed_views.rs"))
            .unwrap();
    assert!(feed_views.contains("service: &DaemonService"));
}
