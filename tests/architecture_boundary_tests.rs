use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap()
}

#[test]
fn binary_is_composition_root_only() {
    let binary = read("src/bin/moo-daemon.rs");
    assert!(binary.lines().count() <= 40);
    assert!(binary.contains("DaemonStartup::resolve()?"));
    for forbidden in [
        "DaemonService::",
        "MooClient::connect",
        "tokio::spawn",
        "IpcServer::new",
    ] {
        assert!(!binary.contains(forbidden), "binary contains {forbidden}");
    }
}

#[test]
fn config_parsing_stays_in_config_module() {
    let production = [
        "src/bin/moo-daemon.rs",
        "src/bin/moo-daemon/runtime.rs",
        "src/daemon/lifecycle_config.rs",
    ];
    for path in production {
        let source = read(path);
        assert!(
            !source.contains("toml::from_str"),
            "TOML parsing leaked into {path}"
        );
    }
    assert_eq!(
        read("src/config/app_config.rs")
            .matches("toml::from_str")
            .count(),
        1
    );
}

#[test]
fn tui_does_not_depend_on_opend_protocol_modules() {
    for entry in fs::read_dir(root().join("src/tui")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            let source = fs::read_to_string(&path).unwrap();
            assert!(
                !source.contains("crate::opend"),
                "{} depends on opend",
                path.display()
            );
            assert!(
                !source.contains("crate::proto"),
                "{} depends on proto",
                path.display()
            );
        }
    }
}

#[test]
fn renderers_do_not_perform_ipc_or_state_mutation() {
    for entry in fs::read_dir(root().join("src/tui")).unwrap() {
        let path = entry.unwrap().path();
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        if name.starts_with("render") && name.ends_with(".rs") && !name.contains("tests") {
            let source = fs::read_to_string(&path).unwrap();
            assert!(!source.contains("IpcRequest"), "{name} performs IPC");
            assert!(!source.contains("&mut App"), "{name} mutates App");
        }
    }
}

#[test]
fn core_symbols_have_single_configuration_authority() {
    let config = read("src/config/app_config.rs");
    let daemon_mod = read("src/daemon/mod.rs");
    let lifecycle = read("src/daemon/lifecycle_config.rs");
    assert_eq!(config.matches("pub const DEFAULT_CORE_SYMBOLS").count(), 1);
    assert!(!daemon_mod.contains("core_symbols"));
    assert!(!lifecycle.contains("MOO_CORE_SYMBOLS"));
}

#[test]
fn quote_cache_reads_do_not_acquire_feed_leases() {
    let cache = read("src/daemon/service_snapshot.rs");
    assert!(!cache.contains("FeedLeaseOwner"));
    assert!(!cache.contains("ensure_symbol_feeds"));
    assert!(!cache.contains("subscribe_basic_quote"));
}

#[test]
fn feed_lease_table_is_single_effective_ownership_authority() {
    let table = read("src/daemon/feed_lease.rs");
    assert!(table.contains("pub struct FeedLeaseTable"));
    for path in ["src/daemon/service.rs", "src/daemon/service_core.rs"] {
        assert!(!read(path).contains("aggregate_counts"), "{path}");
    }
}

#[test]
fn rs_readiness_has_one_policy_entry_point_and_no_legacy_non_empty_shortcut() {
    let policy = read("src/daemon/rs_cache_readiness.rs");
    let service = read("src/daemon/service_relative_strength_kline.rs");
    assert_eq!(policy.matches("pub fn assess_k1m_cache").count(), 1);
    assert_eq!(service.matches("assess_k1m_cache(").count(), 1);
    assert!(!service.contains("is_some_and(|candles| !candles.is_empty())"));
}

#[test]
fn watchlist_remote_reads_and_mutations_have_separate_daemon_owners() {
    let remote = read("src/daemon/service_watchlist_remote.rs");
    let mutations = read("src/daemon/service_watchlist.rs");
    let reorder = read("src/daemon/service_watchlist_reorder.rs");

    for method in [
        "fetch_watchlist_groups_from_opend",
        "get_watchlist_securities_from_opend",
        "list_custom_groups_cached",
        "reresolve_watchlist_group",
    ] {
        assert!(remote.contains(method), "remote owner missing {method}");
    }
    for definition in [
        "pub async fn fetch_watchlist_groups_from_opend",
        "pub async fn get_watchlist_securities_from_opend",
        "pub(crate) async fn list_custom_groups_cached",
        "pub async fn reresolve_watchlist_group",
    ] {
        assert!(
            !mutations.contains(definition),
            "mutation owner defines remote operation {definition}"
        );
    }
    assert!(mutations.contains("add_symbols_to_configured_custom_group"));
    assert!(mutations.contains("remove_symbols_from_configured_custom_group"));
    assert!(mutations.contains("refresh_watchlist_runtime().await?"));
    assert!(reorder.contains("reorder_configured_custom_group_transaction"));
    assert!(reorder.contains("watchlist_reorder_lock"));
}

#[test]
fn optional_daemon_client_defaults_are_typed_capability_failures() {
    let source = read("src/daemon/service_client.rs");
    for capability in ["subscription status", "plate security", "plate set"] {
        assert!(
            source.contains(&format!(
                "MooError::UnsupportedCapability(\"{capability}\")"
            )),
            "optional capability {capability} must not silently become an internal failure"
        );
    }
    assert!(!source.contains("MooError::Internal(\"subscription status unavailable"));
    assert!(!source.contains("MooError::Internal(\"plate security unavailable"));
    assert!(!source.contains("MooError::Internal(\"plate set unavailable"));
}

#[test]
fn startup_order_is_explicit_and_shutdown_owns_spawned_tasks() {
    let runtime = read("src/bin/moo-daemon/runtime.rs");
    let bootstrap_source = read("src/bin/moo-daemon/bootstrap.rs");
    let router = runtime.find("start_push_routers()").unwrap();
    let ipc = runtime.find("IpcServer::new").unwrap();
    let supervisor = runtime.find("run_opend_supervisor(").unwrap();
    let acquisition = bootstrap_source.find("startup_feed_acquisition(").unwrap();
    let core = bootstrap_source.find("register_core_symbols(").unwrap();
    assert!(router < ipc && ipc < supervisor);
    assert!(acquisition < core);
    assert!(runtime.contains("push_routers.stop().await"));
    assert_eq!(runtime.matches("stop_drain_task(").count(), 6); // five calls plus helper definition
    for task in ["BasicQuote", "OrderBook", "Ticker", "Kline", "Timeline"] {
        assert!(runtime.contains(&format!("\"{task}\"")));
    }
}

#[test]
fn renderers_use_shared_security_formatter() {
    for path in [
        "src/tui/render_rank.rs",
        "src/tui/app_live.rs",
        "src/tui/app_reload.rs",
        "src/tui/app_rank.rs",
        "src/tui/data_integrity.rs",
        "src/tui/live_diagnostics.rs",
    ] {
        assert!(!read(path).contains("fn format_symbol("), "{path}");
        assert!(!read(path).contains("fn format_security("), "{path}");
    }
}

#[test]
fn rs_session_times_have_single_production_authority() {
    let policy = read("src/daemon/rs_cache_readiness.rs");
    for authority in [
        "OPENING_AUCTION_START_SECONDS",
        "REGULAR_OPEN_SECONDS",
        "REGULAR_CLOSE_SECONDS",
        "CLOSING_GRACE_END_SECONDS",
        "OFFICIAL_OPEN_TIME",
        "OPEND_END_LABELED_OPEN_TIME",
        "HALF_DAY_COMPLETION_TIME",
        "FULL_DAY_COMPLETION_TIME",
        "EASTERN_SESSION_WINDOWS",
    ] {
        assert!(policy.contains(authority), "{authority}");
    }
    assert!(!policy.contains("9 * 3_600"));
    assert!(!policy.contains("16 * 3_600"));
}

#[test]
fn rank_refresh_duration_has_single_authority_and_theme_feedback_is_removed() {
    let rank = read("src/tui/period_rank.rs");
    let rank_app = read("src/tui/app_rank.rs");
    assert!(rank.contains("pub const RANK_REFRESH_INTERVAL: Duration"));
    assert!(!rank_app.contains("Duration::from_secs(5)"));
    assert!(!root().join("src/tui/theme_feedback.rs").exists());
}
