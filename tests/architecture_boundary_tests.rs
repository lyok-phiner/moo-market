use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap()
}

#[test]
fn binary_is_composition_root_only() {
    // 000S.10: the binary owns lifecycle command dispatch and delegates the
    // daemon runtime to command::run_daemon (which resolves DaemonStartup).
    // Cap raised 40→50 at v0.0.6: the static-metadata series added the
    // --version banner and VerifyStaticCache dispatch arms to main; the
    // composition-root invariant (no service/client/spawn below) is unchanged.
    // Further growth is a GOV-003 decomposition candidate.
    let binary = read("crates/moo-daemon-core/src/bin/moo-daemon.rs");
    let command = read("crates/moo-daemon-core/src/bin/moo-daemon/command.rs");
    assert!(binary.lines().count() <= 50);
    assert!(binary.contains("command::parse"));
    assert!(binary.contains("command::run_daemon"));
    assert!(command.contains("DaemonStartup::resolve()?"));
    for forbidden in ["DaemonService::", "tokio::spawn", "IpcServer::new"] {
        assert!(!binary.contains(forbidden), "binary contains {forbidden}");
        assert!(!command.contains(forbidden), "command contains {forbidden}");
    }
    // v0.0.6: command_ops constructs MooClient for CLI daemon operations (the
    // opend_client guard requires exactly that); only the thin binary itself
    // must stay free of client construction.
    assert!(
        !binary.contains("MooClient::connect"),
        "binary contains MooClient::connect"
    );
}

#[test]
fn config_parsing_stays_in_config_module() {
    let production = [
        "crates/moo-daemon-core/src/bin/moo-daemon.rs",
        "crates/moo-daemon-core/src/bin/moo-daemon/runtime.rs",
        "crates/moo-daemon-core/src/daemon/lifecycle_config.rs",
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
    for entry in fs::read_dir(root().join("crates/moo-tui-core/src/tui")).unwrap() {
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
    for entry in fs::read_dir(root().join("crates/moo-tui-core/src/tui")).unwrap() {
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
    let daemon_mod = read("crates/moo-daemon-core/src/daemon/mod.rs");
    let lifecycle = read("crates/moo-daemon-core/src/daemon/lifecycle_config.rs");
    assert_eq!(config.matches("pub const DEFAULT_CORE_SYMBOLS").count(), 1);
    assert!(!daemon_mod.contains("core_symbols"));
    assert!(!lifecycle.contains("MOO_CORE_SYMBOLS"));
}

#[test]
fn quote_cache_reads_do_not_acquire_feed_leases() {
    let cache = read("crates/moo-daemon-core/src/daemon/service_snapshot.rs");
    assert!(!cache.contains("FeedLeaseOwner"));
    assert!(!cache.contains("ensure_symbol_feeds"));
    assert!(!cache.contains("subscribe_basic_quote"));
}

#[test]
fn feed_lease_table_is_single_effective_ownership_authority() {
    let table = read("crates/moo-subscription-runtime/src/feed_lease.rs");
    assert!(table.contains("pub struct FeedLeaseTable"));
    for path in [
        "crates/moo-daemon-core/src/daemon/service.rs",
        "crates/moo-daemon-core/src/daemon/service_core.rs",
    ] {
        assert!(!read(path).contains("aggregate_counts"), "{path}");
    }
}

#[test]
fn watchlist_remote_reads_and_mutations_have_separate_daemon_owners() {
    let remote = read("crates/moo-daemon-core/src/daemon/service_watchlist_remote.rs");
    let mutations = read("crates/moo-daemon-core/src/daemon/service_watchlist.rs");
    let reorder = read("crates/moo-daemon-core/src/daemon/service_watchlist_reorder.rs");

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
    let source = read("crates/moo-daemon-core/src/daemon/service_client.rs");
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
    let runtime = read("crates/moo-daemon-core/src/bin/moo-daemon/runtime.rs");
    let bootstrap_source = read("crates/moo-daemon-core/src/bin/moo-daemon/bootstrap.rs");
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
