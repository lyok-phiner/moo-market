//! 000S.27 — IndustryMarketCapability migration governance (final cluster).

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
fn industry_handlers_have_no_daemon_service_parameter() {
    for file in [
        "crates/moo-daemon-core/src/ipc/handlers_us_industry.rs",
        "crates/moo-daemon-core/src/ipc/handlers_market_breadth.rs",
    ] {
        let handler = read(file);
        assert!(handler.contains("&dyn IndustryMarketCapability"), "{file}");
        assert!(!handler.contains("DaemonService"), "{file}");
    }
}

#[test]
fn industry_handlers_use_only_industry_capability() {
    let us = read("crates/moo-daemon-core/src/ipc/handlers_us_industry.rs");
    assert!(us.contains("industry_market.us_industry_movers()"));
    assert!(!us.contains("watchlist"));
    let breadth = read("crates/moo-daemon-core/src/ipc/handlers_market_breadth.rs");
    assert!(breadth.contains("industry_market.get_rise_fall_distribution()"));
    assert!(!breadth.contains("subscribe"));
    assert!(!breadth.contains("status("));
}

#[test]
fn industry_capability_registered() {
    let block = capability_block("IndustryMarketCapability");
    assert!(block.contains("status = \"implemented\""));
    assert!(block.contains("migration_phase = \"000S.27\""));
    assert!(block.contains("methods = [\"us_industry_movers\", \"get_rise_fall_distribution\"]"));
}

#[test]
fn all_capabilities_are_implemented() {
    let implemented = registry()
        .lines()
        .filter(|l| l.contains("status = \"implemented\""))
        .count();
    let planned = registry()
        .lines()
        .filter(|l| l.contains("status = \"planned\""))
        .count();
    assert_eq!(implemented, 8, "all 8 capabilities must be implemented");
    assert_eq!(planned, 0, "no capability may remain planned");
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
        assert!(
            capability_block(name).contains("status = \"implemented\""),
            "{name} not implemented"
        );
    }
}

#[test]
fn industry_behavior_unchanged() {
    let us = read("crates/moo-daemon-core/src/ipc/handlers_us_industry.rs");
    assert!(us.contains("IpcResponse::UsIndustryDirectionalRankings"));
    assert!(us.contains("IpcResponse::MarketDataViewError"));
    let breadth = read("crates/moo-daemon-core/src/ipc/handlers_market_breadth.rs");
    assert!(breadth.contains("IpcResponse::MarketBreadth"));
    assert!(breadth.contains("Market::Us"));
    assert!(breadth.contains("GetMarketBreadth unsupported market"));
}

#[test]
fn focused_scope_excludes_other_clusters() {
    let status = read("crates/moo-daemon-core/src/ipc/handlers_status.rs");
    assert!(status.contains("&dyn StatusHealthCapability"));
    let watchlist = read("crates/moo-daemon-core/src/ipc/handlers_watchlist.rs");
    assert!(watchlist.contains("&dyn WatchlistCapability"));
    let timeline = read("crates/moo-daemon-core/src/ipc/handlers_timeline.rs");
    assert!(timeline.contains("&dyn TimelineProviderCapability"));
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
        "IndustryMarketCapability",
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
        "IndustryMarketCapability",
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
fn no_god_capability_trait() {
    let cap = read("crates/moo-daemon-core/src/daemon/capabilities.rs");
    let industry = &cap[cap.find("pub trait IndustryMarketCapability").unwrap()..];
    assert!(industry.contains("us_industry_movers"));
    assert!(industry.contains("get_rise_fall_distribution"));
    assert!(!industry.contains("subscribe"));
    assert!(!industry.contains("watchlist"));
    assert!(!industry.contains("status("));
}

#[test]
fn focused_scope_is_package_bounded() {
    let planner = read("scripts/validation/validate.sh");
    assert!(planner.contains("capability_industry_market"));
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
fn checkpoint_is_separate_phase() {
    // The spec requires the workspace-wide validation checkpoint to be a
    // separate phase after this migration; this phase must not run it.
    let report = read("docs/architecture/capabilities.md");
    assert!(
        report.contains("checkpoint phase"),
        "capabilities.md must document the deferred checkpoint phase"
    );
}
