//! 000S.22 — SubscriptionControlCapability migration governance.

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

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap()
}

#[test]
fn subscription_handler_has_no_daemon_service_parameter() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_subscriptions.rs");
    assert!(handler.contains("&dyn SubscriptionControlCapability"));
    assert!(!handler.contains("&DaemonService"));
    assert!(!handler.contains("DaemonService"));
}

#[test]
fn subscription_handler_uses_only_subscription_capability() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_subscriptions.rs");
    assert!(handler.contains("subscription_capability"));
    assert!(handler.contains("ensure_symbol_feeds_for"));
    assert!(handler.contains("release_symbol_feeds_for"));
    assert!(handler.contains("add_interests_for_subscriber"));
    // No market-data or timeline reads absorbed into the subscription handler.
    assert!(!handler.contains("get_snapshot"));
    assert!(!handler.contains("timeline_snapshot_by_key"));
}

#[test]
fn subscription_capability_uses_registered_contracts() {
    let cap = read("crates/moo-subscription-runtime/src/subscription_capability.rs");
    for contract in [
        "IpcEvent",
        "BasicQuote",
        "SymbolView",
        "Security",
        "SubType",
        "MarketDataFeed",
    ] {
        assert!(cap.contains(contract), "missing contract {contract}");
    }
    assert!(!cap.contains("DaemonService"));
}

#[test]
fn subscription_capability_registered_implemented() {
    let block = capability_block("SubscriptionControlCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.22\""));
}

#[test]
fn previous_capabilities_remain_implemented() {
    for name in ["ResidentManifestCapability", "StatusHealthCapability"] {
        let block = capability_block(name);
        assert!(
            block.contains("status = \"implemented\""),
            "{name} dropped!"
        );
        assert!(!block.contains("status = \"planned\""));
    }
}

#[test]
fn unmigrated_capabilities_became_implemented() {
    // 000S.22 freeze ended with 000S.27; the checkpoint verifies all
    // capabilities are implemented.
    for name in [
        "MarketDataViewsCapability",
        "TimelineProviderCapability",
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
fn subscribe_response_is_unchanged() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_subscriptions.rs");
    assert!(handler.contains("IpcResponse::SubscribeAck"));
    assert!(handler.contains("IpcResponse::SubscribeError"));
    assert!(handler.contains("IpcResponse::UnsubscribeAck"));
    assert!(handler.contains("IpcResponse::UnsubscribeError"));
}

#[test]
fn subscribe_events_behavior_is_unchanged() {
    let session = read("crates/moo-daemon-core/src/ipc/session.rs");
    assert!(session.contains("subscribe_events().await"));
    assert!(session.contains("IpcResponse::EventsSubscribed"));
}

#[test]
fn remove_subscriber_cleanup_is_unchanged() {
    let session = read("crates/moo-daemon-core/src/ipc/session.rs");
    assert!(session.contains("remove_subscriber(subscriber_id).await"));
}

#[test]
fn zero_client_semantics_are_unchanged() {
    // remove_subscriber path still exercised by the session teardown; the
    // adapter delegates to the daemon's existing cleanup (no new behavior).
    let adapter = read("crates/moo-daemon-core/src/daemon/capability_adapters.rs");
    assert!(adapter.contains("DaemonService::remove_subscriber(self, subscriber_id)"));
}

#[test]
fn focused_subscription_plan_excludes_other_clusters() {
    let watchlist = read("crates/moo-daemon-core/src/ipc/handlers_watchlist.rs");
    assert!(watchlist.contains("&dyn WatchlistCapability"));
    // The feed-views file keeps &DaemonService only for the frozen
    // market-data remainder (GetOrderBookView/GetTickerView/GetCandlesView/
    // GetMarketDataView/GetSnapshot); timeline arms migrated in 000S.25.
    let feed_views = read("crates/moo-daemon-core/src/ipc/handlers_feed_views.rs");
    assert!(feed_views.contains("service: &DaemonService"));
    assert!(!feed_views.contains("GetTimelineView"));
}

#[test]
fn implemented_capability_has_complete_provenance() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
    ] {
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
        assert!(commit.contains('"'), "{name} commit must be quoted");
    }
}

#[test]
fn permanent_governance_replaces_micro_migration_policy() {
    // 000S.22 established the micro-migration focused-validation policy for
    // the 000S.20-000S.27 program; 000S.30 replaced it with the permanent
    // standing governance posture (program complete, architecture frozen).
    let agents = read("AGENTS.md");
    assert!(
        agents.contains("Permanent governance") && agents.contains("--governance"),
        "AGENTS.md must document the standing governance gate"
    );
    let workflow = read("docs/developer_validation_workflow.md");
    assert!(
        workflow.contains("--governance"),
        "developer_validation_workflow.md must document --governance"
    );
}

#[test]
fn subscription_capability_registry_entry_is_complete() {
    let block = capability_block("SubscriptionControlCapability");
    for field in [
        "owner_crate = \"moo-subscription-runtime\"",
        "compile_cluster = \"subscription\"",
        "focused_validation_scope = \"capability_subscription\"",
        "adapter_owner = \"moo-daemon-core\"",
        "relink_budget =",
        "direct_dependencies =",
    ] {
        assert!(block.contains(field), "registry entry missing {field}");
    }
}

#[test]
fn implemented_capabilities_have_real_commit_objects() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
    ] {
        let block = capability_block(name);
        let commit = block
            .lines()
            .find(|l| l.starts_with("implementation_commit ="))
            .unwrap()
            .split('=')
            .nth(1)
            .unwrap()
            .trim()
            .trim_matches('"');
        let status = std::process::Command::new("git")
            .args(["cat-file", "-t", commit])
            .current_dir(root())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&status.stdout).trim().to_string();
        assert!(
            status.status.success() && (stdout == "commit" || stdout == "tag"),
            "{name} commit {commit} is not a real git object"
        );
    }
}

#[test]
fn all_implemented_capabilities_are_used() {
    // 000S.28 checkpoint: all capabilities are implemented and wired into
    // the IPC handler surface.
    for name in [
        "MarketDataViewsCapability",
        "TimelineProviderCapability",
        "WarmBootstrapCapability",
        "IndustryMarketCapability",
    ] {
        let grep = std::process::Command::new("grep")
            .args(["-rn", name, "crates/moo-daemon-core/src/ipc/"])
            .current_dir(root())
            .output()
            .unwrap();
        assert!(
            grep.status.success(),
            "implemented capability {name} not referenced by an IPC handler"
        );
    }
}

#[test]
fn no_god_capability_trait() {
    let cap = read("crates/moo-subscription-runtime/src/subscription_capability.rs");
    assert!(!cap.contains("watchlist"));
    assert!(!cap.contains("status("));
    let status_cap = read("crates/moo-daemon-core/src/daemon/capabilities.rs");
    assert!(!status_cap.contains("subscribe"));
}

#[test]
fn focused_subscription_scope_is_package_bounded() {
    let planner = read("scripts/validation/validate.sh");
    assert!(planner.contains("capability_subscription"));
    assert!(planner.contains("moo-subscription-runtime"));
    assert!(planner.contains("moo-daemon-core"));
}

#[test]
fn no_worktree_or_alternate_target_used() {
    let wl = std::process::Command::new("git")
        .args(["worktree", "list"])
        .current_dir(root())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&wl.stdout);
    let count = stdout.lines().count();
    assert_eq!(count, 1, "expected exactly one worktree: {stdout}");
    assert_eq!(std::env::var("CARGO_TARGET_DIR").unwrap_or_default(), "");
}
