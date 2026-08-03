//! 000S.25 — TimelineProviderCapability migration governance.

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
fn timeline_handlers_have_no_daemon_service_parameter() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_timeline.rs");
    assert!(handler.contains("&dyn TimelineProviderCapability"));
    assert!(!handler.contains("DaemonService"));
}

#[test]
fn timeline_handlers_use_only_timeline_capability() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_timeline.rs");
    assert!(handler.contains("timeline.timeline_view(symbol)"));
    assert!(handler.contains("timeline.timeline_snapshot_by_key(&key)"));
    assert!(!handler.contains("watchlist"));
    assert!(!handler.contains("symbol_view("));
    assert!(!handler.contains("status("));
    // ByKey lifecycle arms additionally receive the subscription capability
    // for lease coordination (ensure/release_symbol_feeds_for is a
    // SubscriptionControlCapability method per 000S.22).
    assert!(handler.contains("&dyn SubscriptionControlCapability"));
    assert!(handler.contains("subscription"));
    assert!(handler.contains("ensure_symbol_feeds_for"));
    assert!(handler.contains("release_symbol_feeds_for"));
}

#[test]
fn timeline_capability_registered() {
    let block = capability_block("TimelineProviderCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.25\""));
    assert!(block.contains("methods = [\"timeline_view\", \"timeline_snapshot_by_key\"]"));
}

#[test]
fn previous_capabilities_remain_implemented() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
        "MarketDataViewsCapability",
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
    let block = capability_block("IndustryMarketCapability");
    assert!(
        block.contains("status = \"implemented\""),
        "IndustryMarket must be implemented after 000S.27"
    );
    assert!(
        !block.contains("status = \"planned\""),
        "IndustryMarket must not remain planned after 000S.27"
    );
}

#[test]
fn timeline_behavior_unchanged() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_timeline.rs");
    for fragment in [
        "IpcResponse::TimelineSnapshot",
        "IpcResponse::TimelineStatus",
        "moo::TimelineStatus::Ready",
        "moo::TimelineStatus::Loading",
        "moo::TimelineStatus::Stale",
        "moo::TimelineStatus::Error",
        "moo::TimelineStatus::Unavailable",
        "TimelineDatasetSource::MemoryCache",
        "TimelineAcquisitionState::Ready",
    ] {
        assert!(handler.contains(fragment), "missing {fragment}");
    }
}

#[test]
fn focused_timeline_scope_excludes_other_clusters() {
    let feed_views = read("crates/moo-daemon-core/src/ipc/handlers_feed_views.rs");
    assert!(feed_views.contains("service: &DaemonService"));
    assert!(!feed_views.contains("GetTimelineView"));
    assert!(!feed_views.contains("timeline_snapshot_by_key"));
    let market = read("crates/moo-daemon-core/src/ipc/handlers_market_data_views.rs");
    assert!(market.contains("&dyn MarketDataViewsCapability"));
}

#[test]
fn implemented_capabilities_have_complete_provenance() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
        "MarketDataViewsCapability",
        "TimelineProviderCapability",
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
        "TimelineProviderCapability",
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
fn migrated_cluster_handlers_have_no_daemon_service() {
    // 000S.28 checkpoint: the 8 capability-migrated handler files must have
    // zero &DaemonService references. (S25 originally asserted the planned
    // capability was unused; that premise ended with 000S.27.)
    let migrated = [
        "handlers_resident_manifest.rs",
        "handlers_status.rs",
        "handlers_subscriptions.rs",
        "handlers_watchlist.rs",
        "handlers_custom_groups.rs",
        "handlers_market_data_views.rs",
        "handlers_timeline.rs",
        "handlers_warm_bootstrap.rs",
        "handlers_us_industry.rs",
        "handlers_market_breadth.rs",
    ];
    for file in migrated {
        let content = read(&format!("crates/moo-daemon-core/src/ipc/{file}"));
        assert!(
            !content.contains("DaemonService"),
            "{file} still references DaemonService"
        );
    }
    // Documented remaining seams (dispatch / server session / product pilot /
    // the 000S.24-frozen feed-views remainder) are NOT migrated handler files;
    // they remain &DaemonService by explicit scope decisions (000S.22, 000S.24).
}

#[test]
fn no_god_capability_trait() {
    let cap = read("crates/moo-market-data-service/src/capabilities.rs");
    let timeline = &cap[cap.find("pub trait TimelineProviderCapability").unwrap()..];
    assert!(!timeline.contains("watchlist"));
    assert!(!timeline.contains("subscribe"));
    assert!(!timeline.contains("symbol_view"));
    assert!(!timeline.contains("status("));
}

#[test]
fn focused_scope_is_package_bounded() {
    let planner = read("scripts/validation/validate.sh");
    assert!(planner.contains("capability_timeline"));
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
