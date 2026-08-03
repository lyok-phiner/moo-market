//! 000S.23 — WatchlistCapability migration governance.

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
fn watchlist_handler_has_no_daemon_service_parameter() {
    for file in [
        "crates/moo-daemon-core/src/ipc/handlers_watchlist.rs",
        "crates/moo-daemon-core/src/ipc/handlers_custom_groups.rs",
    ] {
        let handler = read(file);
        assert!(handler.contains("&dyn WatchlistCapability"), "{file}");
        assert!(!handler.contains("DaemonService"), "{file}");
    }
}

#[test]
fn watchlist_handler_uses_only_watchlist_capability() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_watchlist.rs");
    assert!(handler.contains("watchlist_capability"));
    assert!(handler.contains("watchlist_snapshot"));
    assert!(handler.contains("commit_configured_watchlist_membership"));
    // Market-data reads were relocated, not absorbed.
    assert!(!handler.contains("symbol_view("));
    assert!(!handler.contains("get_watchlist_market_data_view"));
    let groups = read("crates/moo-daemon-core/src/ipc/handlers_custom_groups.rs");
    assert!(!groups.contains("symbol_view("));
    assert!(!groups.contains("get_watchlist_market_data_view"));
}

#[test]
fn watchlist_capability_registered() {
    let block = capability_block("WatchlistCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.23\""));
    assert!(block.contains("compile_cluster = \"watchlist\""));
    assert!(block.contains("owner_crate = \"moo-daemon-core\""));
}

#[test]
fn previous_capabilities_remain_implemented() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
    ] {
        let block = capability_block(name);
        assert!(
            block.contains("status = \"implemented\""),
            "{name} dropped!"
        );
    }
}

#[test]
fn remaining_capabilities_remain_planned() {
    for name in [
        "MarketDataViewsCapability",
        "TimelineProviderCapability",
        "WarmBootstrapCapability",
        "IndustryMarketCapability",
    ] {
        assert!(
            capability_block(name).contains("status = \"planned\""),
            "{name} must remain planned"
        );
    }
}

#[test]
fn watchlist_behavior_unchanged() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_watchlist.rs");
    for response in [
        "IpcResponse::WatchlistSnapshot",
        "IpcResponse::WatchlistView",
        "IpcResponse::WatchlistSecurities",
        "IpcResponse::WatchlistModified",
        "IpcResponse::WatchlistGroups",
        "IpcResponse::WatchlistGroupsResult",
        "IpcResponse::WatchlistError",
    ] {
        assert!(handler.contains(response), "missing {response}");
    }
    let groups = read("crates/moo-daemon-core/src/ipc/handlers_custom_groups.rs");
    for response in [
        "IpcResponse::RefreshWatchlistAck",
        "IpcResponse::CustomGroups",
        "IpcResponse::CustomGroupSymbols",
        "IpcResponse::CustomGroupMutation",
        "IpcResponse::WatchlistReordered",
        "IpcResponse::CustomGroupSet",
        "IpcResponse::WatchlistModifyAck",
    ] {
        assert!(groups.contains(response), "missing {response}");
    }
}

#[test]
fn focused_watchlist_scope_excludes_other_clusters() {
    let status = read("crates/moo-daemon-core/src/ipc/handlers_status.rs");
    assert!(status.contains("&dyn StatusHealthCapability"));
    let subscriptions = read("crates/moo-daemon-core/src/ipc/handlers_subscriptions.rs");
    assert!(subscriptions.contains("&dyn SubscriptionControlCapability"));
    let feed_views = read("crates/moo-daemon-core/src/ipc/handlers_feed_views.rs");
    assert!(feed_views.contains("service: &DaemonService"));
}

#[test]
fn implemented_capabilities_have_complete_provenance() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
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
fn implemented_capabilities_have_real_commit_objects() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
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
fn planned_capabilities_are_not_used() {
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
            !grep.status.success(),
            "planned capability {name} referenced by an IPC handler"
        );
    }
}

#[test]
fn no_god_capability_trait() {
    let cap = read("crates/moo-daemon-core/src/daemon/capabilities.rs");
    assert!(!cap.contains("subscribe("));
    assert!(!cap.contains("resident_manifest_snapshot"));
    let subscription_cap = read("crates/moo-subscription-runtime/src/subscription_capability.rs");
    assert!(!subscription_cap.contains("watchlist"));
}

#[test]
fn focused_watchlist_scope_is_package_bounded() {
    let planner = read("scripts/validation/validate.sh");
    assert!(planner.contains("capability_watchlist"));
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
    assert_eq!(stdout.lines().count(), 1, "expected one worktree: {stdout}");
    assert_eq!(std::env::var("CARGO_TARGET_DIR").unwrap_or_default(), "");
}

#[test]
fn opend_generation_not_absorbed_as_status() {
    // S21 decided opend_status belongs to the watchlist cluster; the only
    // watchlist-cluster use is the connection generation (no status model).
    let file = read("crates/moo-daemon-core/src/daemon/capabilities.rs");
    let cap = &file[file.find("pub trait WatchlistCapability").unwrap()..];
    assert!(cap.contains("opend_connection_generation"));
    assert!(!cap.contains("DaemonStatus"));
    assert!(!cap.contains("subscribe("));
}
