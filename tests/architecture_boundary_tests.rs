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

#[test]
fn rs_identity_and_eligibility_boundaries_stay_shared() {
    // GOV-032: lock the GOV-031 architecture. The RS panel model must consume
    // the shared US Symbol→Security identity helper and the GOV-011 shared
    // eligibility predicates instead of reconstructing either inline.
    let panel = read("crates/moo-tui-core/src/tui/watchlist_charts/rs_panel_model.rs");
    let pipeline = read("crates/moo-tui-core/src/tui/app_rs_pipeline.rs");
    let helpers = read("src/api/helpers.rs");
    let hydration = read("src/app/runtime/rs_hydration_batch.rs");

    // Identity boundary: panel model must not reconstruct Security inline.
    assert!(
        panel.matches("us_security_from_symbol").count() >= 2,
        "panel model must use the shared US identity helper for tracked+benchmark"
    );
    assert!(
        !panel.contains("Security::new("),
        "panel model must not reconstruct Security inline; use us_security_from_symbol"
    );

    // Identity boundary: Path-B production code uses the shared helper. The
    // only inline Security::new(Market::Us, ...) is the #[cfg(test)] support
    // probe, which must precede the production event/timeline functions.
    let production_marker = "fn recompute_live_rs_for_event";
    let probe_at = pipeline.find("live_rs_support_snapshot_for_test");
    let production_at = pipeline.find(production_marker);
    assert!(
        pipeline.contains("us_security_from_symbol(&target)"),
        "Path B event dispatch must use the shared identity helper"
    );
    assert!(
        pipeline.contains("us_security_from_symbol(&benchmark)"),
        "Path B timeline recompute must use the shared identity helper"
    );
    if let (Some(probe), Some(production)) = (probe_at, production_at) {
        // Sanity: the probe is real and precedes production code (byte offsets).
        assert!(probe < production, "test probe must precede production fns");
        // Any inline Security::new must sit inside the probe region.
        let probe_region = &pipeline[probe..production];
        let outside = &pipeline[production..];
        assert!(
            !outside.contains("Security::new("),
            "production Path B must not reconstruct Security inline"
        );
        // The probe itself owns the only trusted inline reconstruction.
        assert!(
            probe_region.contains("Security::new("),
            "expected the cfg(test) support probe to own the inline reconstruction"
        );
    } else {
        assert!(
            !pipeline.contains("Security::new("),
            "pipeline must not reconstruct Security inline"
        );
    }

    // Eligibility boundary: panel model consumes the shared predicates and
    // must not reintroduce the field-by-field inline block GOV-031 removed.
    assert!(
        panel.contains("live_pair_alignment_ok"),
        "panel model must consume live_pair_alignment_ok"
    );
    assert!(
        panel.contains("live_envelope_revisions_match_current"),
        "panel model must consume live_envelope_revisions_match_current"
    );
    for forbidden in [
        "benchmark_forming.market_session",
        "benchmark_forming.minute_identity",
        "live.tracked_completed_revision == tracked.completed_revision",
        "live.benchmark_live_revision == benchmark_snapshot.live_revision",
    ] {
        assert!(
            !panel.contains(forbidden),
            "panel model must not duplicate the eligibility field comparisons inline: {forbidden}"
        );
    }

    // Helper ownership: defined once in the API identity layer, not in the
    // hydration batch module.
    assert!(
        helpers.contains("pub fn us_security_from_symbol"),
        "us_security_from_symbol must live in src/api/helpers.rs"
    );
    assert!(
        !hydration.contains("fn us_security_from_symbol"),
        "us_security_from_symbol must not live in rs_hydration_batch.rs"
    );
}
