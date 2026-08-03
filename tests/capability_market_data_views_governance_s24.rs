//! 000S.24 — MarketDataViewsCapability migration governance.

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
fn feed_views_handlers_have_no_daemon_service_parameter() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_market_data_views.rs");
    assert!(handler.contains("&dyn MarketDataViewsCapability"));
    assert!(!handler.contains("DaemonService"));
}

#[test]
fn feed_views_handlers_use_only_market_data_views_capability() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_market_data_views.rs");
    assert!(handler.contains("market_data_views.symbol_view(symbol)"));
    assert!(handler.contains("get_watchlist_market_data_view"));
    assert!(!handler.contains("watchlist_snapshot"));
    assert!(!handler.contains("subscribe"));
    assert!(!handler.contains("status("));
}

#[test]
fn market_data_views_capability_registered() {
    let block = capability_block("MarketDataViewsCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.24\""));
    assert!(block.contains("owner_crate = \"moo-market-data-service\""));
    assert!(block.contains("methods = [\"symbol_view\", \"get_watchlist_market_data_view\"]"));
}

#[test]
fn previous_capabilities_remain_implemented() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
    ] {
        let block = capability_block(name);
        assert!(
            block.contains("status = \"implemented\""),
            "{name} dropped!"
        );
    }
}

#[test]
fn remaining_capabilities_became_implemented() {
    // 000S.25-000S.27 completed the remaining clusters; S24's freeze ended.
    for name in [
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
fn symbol_view_response_unchanged() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_market_data_views.rs");
    assert!(handler.contains("IpcResponse::SymbolView"));
    assert!(handler.contains("request_id"));
    assert!(handler.contains("view"));
    // cache-hit trace preserved
    assert!(handler.contains("cache_hit"));
}

#[test]
fn watchlist_market_data_view_response_unchanged() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_market_data_views.rs");
    assert!(handler.contains("IpcResponse::WatchlistMarketDataViewResult"));
    assert!(handler.contains("group_name"));
    assert!(handler.contains("periods"));
}

#[test]
fn focused_market_data_views_scope_excludes_other_clusters() {
    let feed_views = read("crates/moo-daemon-core/src/ipc/handlers_feed_views.rs");
    assert!(feed_views.contains("service: &DaemonService"));
    assert!(!feed_views.contains("handle_get_symbol_view"));
    assert!(!feed_views.contains("handle_get_watchlist_market_data_view"));
    let watchlist = read("crates/moo-daemon-core/src/ipc/handlers_watchlist.rs");
    assert!(watchlist.contains("&dyn WatchlistCapability"));
}

#[test]
fn implemented_capabilities_have_complete_provenance() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
        "MarketDataViewsCapability",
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
        "MarketDataViewsCapability",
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
fn every_capability_is_used_by_an_ipc_handler() {
    // 000S.28 checkpoint: all 8 capabilities are implemented and wired.
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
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
            "implemented capability {name} not referenced by any IPC handler"
        );
    }
}

#[test]
fn no_god_capability_trait() {
    let cap = read("crates/moo-market-data-service/src/capabilities.rs");
    let start = cap.find("pub trait MarketDataViewsCapability").unwrap();
    let end = cap.find("pub trait TimelineProviderCapability").unwrap();
    let market = &cap[start..end];
    assert!(!market.contains("watchlist_snapshot"));
    assert!(!market.contains("subscribe"));
    assert!(!market.contains("status("));
    assert!(!market.contains("timeline_view"));
    assert!(!market.contains("fn timeline"));
}

#[test]
fn focused_scope_is_package_bounded() {
    let planner = read("scripts/validation/validate.sh");
    assert!(planner.contains("capability_market_data_views"));
    assert!(planner.contains("moo-market-data-service"));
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
