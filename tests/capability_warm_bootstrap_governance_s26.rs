//! 000S.26 — WarmBootstrapCapability migration governance.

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
fn warm_bootstrap_handlers_have_no_daemon_service_parameter() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_warm_bootstrap.rs");
    assert!(handler.contains("&dyn WarmBootstrapCapability"));
    assert!(!handler.contains("DaemonService"));
}

#[test]
fn warm_bootstrap_handlers_use_only_declared_capabilities() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_warm_bootstrap.rs");
    // Own cluster: warm-cached reads + accounting via WarmBootstrapCapability.
    assert!(handler.contains("warm_bootstrap.warm_cached_symbol_views"));
    assert!(handler.contains("warm_cached_timeline_view"));
    assert!(handler.contains("warm_cached_candles_view"));
    assert!(handler.contains("record_warm_bootstrap_attempt"));
    assert!(handler.contains("record_warm_bootstrap_fallback"));
    assert!(handler.contains("record_warm_bootstrap_success"));
    // Cross-cluster reads come from their owning capabilities.
    assert!(handler.contains("&dyn WatchlistCapability"));
    assert!(handler.contains("&dyn StatusHealthCapability"));
    assert!(handler.contains("watchlist.watchlist_membership_publication"));
    assert!(handler.contains("watchlist.watchlist_snapshot"));
    assert!(handler.contains("watchlist.watchlist_view"));
    assert!(handler.contains("status_health.status()"));
}

#[test]
fn warm_bootstrap_capability_registered() {
    let block = capability_block("WarmBootstrapCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.26\""));
    assert!(block.contains("compile_cluster = \"warm_bootstrap\""));
    assert!(block
        .contains("injected_capabilities = [\"WatchlistCapability\", \"StatusHealthCapability\"]"));
}

#[test]
fn previous_capabilities_remain_implemented() {
    for name in [
        "ResidentManifestCapability",
        "StatusHealthCapability",
        "SubscriptionControlCapability",
        "WatchlistCapability",
        "MarketDataViewsCapability",
        "TimelineProviderCapability",
    ] {
        let block = capability_block(name);
        assert!(
            block.contains("status = \"implemented\""),
            "{name} dropped!"
        );
    }
}

#[test]
fn industry_market_capability_became_implemented() {
    // The S26 freeze on IndustryMarket ended with the final migration 000S.27.
    let block = capability_block("IndustryMarketCapability");
    assert!(
        block.contains("status = \"implemented\""),
        "IndustryMarket must be implemented after 000S.27"
    );
    assert!(!block.contains("status = \"planned\""));
}

#[test]
fn warm_bootstrap_behavior_unchanged() {
    let handler = read("crates/moo-daemon-core/src/ipc/handlers_warm_bootstrap.rs");
    for fragment in [
        "IpcResponse::WarmBootstrapPilot",
        "IpcResponse::WarmBootstrapPilotUnavailable",
        "Product capability V1 is required",
        "configured membership is not ready",
        "sequence_fence: publication.version",
        "estimated_payload_bytes",
        "symbol_views",
        "timeline_views",
        "candles_views",
    ] {
        assert!(handler.contains(fragment), "missing {fragment}");
    }
}

#[test]
fn focused_warm_bootstrap_scope_excludes_other_clusters() {
    let status = read("crates/moo-daemon-core/src/ipc/handlers_status.rs");
    assert!(status.contains("&dyn StatusHealthCapability"));
    let watchlist = read("crates/moo-daemon-core/src/ipc/handlers_watchlist.rs");
    assert!(watchlist.contains("&dyn WatchlistCapability"));
    let industry = read("crates/moo-daemon-core/src/ipc/handlers_us_industry.rs");
    // 000S.27 migrated the industry cluster; the checkpoint verifies it.
    assert!(industry.contains("&dyn IndustryMarketCapability"));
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
        "WarmBootstrapCapability",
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
        "WarmBootstrapCapability",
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
fn industry_market_capability_is_wired() {
    // 000S.27 migrated the industry cluster; the checkpoint verifies wiring.
    let grep = std::process::Command::new("grep")
        .args([
            "-rn",
            "IndustryMarketCapability",
            "crates/moo-daemon-core/src/ipc/",
        ])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        grep.status.success(),
        "IndustryMarketCapability not referenced by an IPC handler"
    );
}

#[test]
fn no_god_capability_trait() {
    let cap = read("crates/moo-daemon-core/src/daemon/capabilities.rs");
    let warm = &cap[cap.find("pub trait WarmBootstrapCapability").unwrap()..];
    assert!(!warm.contains("watchlist_membership_publication"));
    assert!(!warm.contains("fn status("));
    assert!(!warm.contains("subscribe"));
    assert!(warm.contains("warm_cached_symbol_views"));
}

#[test]
fn focused_scope_is_package_bounded() {
    let planner = read("scripts/validation/validate.sh");
    assert!(planner.contains("capability_warm_bootstrap"));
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
