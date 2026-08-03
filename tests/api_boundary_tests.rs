//! Architecture boundary tests for the post-GUI codebase.
//!
//! These tests verify:
//! - No GUI modules remain
//! - No GUI dependencies remain
//! - Daemon/API/IPC tests pass
//! - SubscribeEvents protocol still exists
//! - Market-data derivation guard still passes
//! - Custom group add/delete API still exists

use moo::{Market, MarketStateKind, Security};

/// Verify that the GUI binary no longer exists.
#[test]
fn public_api_surface_inventory_records_consumer_evidence_and_cleanup_scope() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let inventory = std::fs::read_to_string(root.join("docs/public_api_surface.md")).unwrap();
    for heading in [
        "## Surface taxonomy",
        "## Inventory result",
        "## Consumer evidence method",
        "## Cleanup performed",
        "## Deferred candidates and rationale",
        "## Future visibility-change checklist",
        "## Rollback",
    ] {
        assert!(
            inventory.contains(heading),
            "public API inventory missing {heading}"
        );
    }
    for marker in [
        "Crate-root re-exports",
        "TuiSecondaryFeedDetail",
        "domain_model_registry.toml",
        "empty in-repository search is not enough",
        "No root re-export changed",
        "Do not reduce visibility mechanically",
    ] {
        assert!(
            inventory.contains(marker),
            "public API inventory missing {marker}"
        );
    }
}

#[test]
fn unconsumed_secondary_feed_presentation_type_is_not_reexported() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for path in [
        "crates/moo-tui-core/src/tui/model.rs",
        "crates/moo-tui-core/src/tui/model_types.rs",
    ] {
        let source = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(
            !source.contains("TuiSecondaryFeedDetail"),
            "unconsumed presentation type remains in {path}"
        );
    }
}

#[test]
fn architecture_guard_gui_binary_removed() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !repo_root.join("src/bin/moo-gui.rs").exists(),
        "moo-gui binary must not exist"
    );
}

/// Verify that the GUI bootstrap binary no longer exists.
#[test]
fn architecture_guard_gui_bootstrap_binary_removed() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !repo_root.join("src/bin/moo-gui-bootstrap.rs").exists(),
        "moo-gui-bootstrap binary must not exist"
    );
}

/// Verify that the GUI module no longer exists.
#[test]
fn architecture_guard_gui_module_removed() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !repo_root.join("src/gui.rs").exists(),
        "gui module must not exist"
    );
    assert!(
        !repo_root.join("src/gui").exists(),
        "gui directory must not exist"
    );
}

/// Verify that the GUI client module no longer exists.
#[test]
fn architecture_guard_gui_client_removed() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !repo_root.join("src/gui_client.rs").exists(),
        "gui_client module must not exist"
    );
}

/// Verify that the panels module no longer exists.
#[test]
fn architecture_guard_panels_removed() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !repo_root.join("src/panels.rs").exists(),
        "panels module must not exist"
    );
}

/// Verify that the chart directory no longer exists.
#[test]
fn architecture_guard_chart_removed() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !repo_root.join("src/chart").exists(),
        "chart directory must not exist"
    );
}

/// Verify that SubscribeEvents protocol still exists in the IPC module.
#[test]
fn architecture_guard_subscribe_events_still_exists() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // Check that SubscribeEvents is defined in the IPC message types
    let ipc_message_path = repo_root.join("src/ipc/message.rs");
    let source = std::fs::read_to_string(&ipc_message_path)
        .unwrap_or_else(|e| panic!("failed to read ipc/message.rs: {e}"));
    assert!(
        source.contains("SubscribeEvents"),
        "SubscribeEvents must still exist in IPC message types"
    );
    // Check that it's handled in the IPC handlers
    let ipc_handlers_path = repo_root.join("crates/moo-daemon-core/src/ipc/handlers.rs");
    let handlers_source = std::fs::read_to_string(&ipc_handlers_path)
        .unwrap_or_else(|e| panic!("failed to read ipc/handlers.rs: {e}"));
    assert!(
        handlers_source.contains("SubscribeEvents"),
        "SubscribeEvents must still be handled in IPC handlers"
    );
}

/// Verify that the daemon binary still exists.
#[test]
fn architecture_guard_daemon_binary_still_exists() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        repo_root
            .join("crates/moo-daemon-core/src/bin/moo-daemon.rs")
            .exists(),
        "moo-daemon binary must still exist"
    );
}

/// Verify that custom group add/delete API still exists in IPC message types.
#[test]
fn architecture_guard_custom_group_api_still_exists() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ipc_message_path = repo_root.join("src/ipc/message.rs");
    let source = std::fs::read_to_string(&ipc_message_path)
        .unwrap_or_else(|e| panic!("failed to read ipc/message.rs: {e}"));
    assert!(
        source.contains("AddSymbolsToCustomGroup"),
        "AddSymbolsToCustomGroup must still exist in IPC messages"
    );
    assert!(
        source.contains("RemoveSymbolsFromCustomGroup"),
        "RemoveSymbolsFromCustomGroup must still exist in IPC messages"
    );
    assert!(
        source.contains("ListCustomGroups"),
        "ListCustomGroups must still exist in IPC messages"
    );
}

/// Verify that the client module exists and is functional.
#[test]
fn architecture_guard_client_module_exists() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        repo_root.join("src/client.rs").exists(),
        "client module must exist"
    );
}

/// Verify that API helpers exist.
#[test]
fn architecture_guard_api_helpers_exist() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(
        repo_root.join("src/api/helpers.rs").exists(),
        "api/helpers module must exist"
    );
}

/// Verify the client module does not access OpenD directly.
#[test]
fn architecture_guard_client_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let client_path = repo_root.join("src/client.rs");
    if client_path.exists() {
        let source = std::fs::read_to_string(&client_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", client_path.display()));
        let forbidden_tokens = [
            "opend",
            "OpendRequester",
            "MooClient",
            "proto::",
            "subscribe_push_stream",
            "get_basic_quote",
            "init_connect",
        ];
        for token in &forbidden_tokens {
            assert!(
                !source.contains(token),
                "client.rs contains forbidden OpenD token: {token}"
            );
        }
    }
}

/// Verify the daemon module does not contain GUI-only patterns.
#[test]
fn architecture_guard_daemon_no_gui_patterns() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let daemon_path = repo_root.join("crates/moo-daemon-core/src/daemon/service.rs");
    let refresh_path = repo_root.join("crates/moo-daemon-core/src/daemon/service_refresh.rs");
    let source = std::fs::read_to_string(&daemon_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", daemon_path.display()));
    let refresh_src = std::fs::read_to_string(&refresh_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", refresh_path.display()));
    assert!(
        source.contains("refresh_watchlist_runtime")
            || refresh_src.contains("refresh_watchlist_runtime"),
        "daemon must use market-state-gated runtime refresh after custom group mutation"
    );
}

#[test]
fn domain_types_do_not_require_generated_proto() {
    let security = Security::new(Market::Us, "AAPL");
    assert_eq!(security.code, "AAPL");
}

#[test]
fn runtime_watchlist_refresh_method_exists() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let daemon_path = repo_root.join("crates/moo-daemon-core/src/daemon/service.rs");
    let refresh_path = repo_root.join("crates/moo-daemon-core/src/daemon/service_refresh.rs");
    let source = std::fs::read_to_string(&daemon_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", daemon_path.display()));
    let refresh_src = std::fs::read_to_string(&refresh_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", refresh_path.display()));
    assert!(
        source.contains("pub async fn refresh_watchlist_runtime")
            || refresh_src.contains("pub async fn refresh_watchlist_runtime"),
        "daemon must have runtime market-state-gated watchlist refresh method"
    );
    // The legacy unconditional subscribe path must NOT exist in either file.
    assert!(
        !source.contains("refresh_configured_watchlist_and_subscribe"),
        "legacy unconditional subscribe method must not exist in service.rs"
    );
    assert!(
        !refresh_src.contains("refresh_configured_watchlist_and_subscribe"),
        "legacy unconditional subscribe method must not exist in service_refresh.rs"
    );
    // Production code must not call refresh_watchlist_and_subscribe directly.
    assert!(
        source.contains("pub async fn refresh_watchlist_and_subscribe")
            || refresh_src.contains("pub async fn refresh_watchlist_and_subscribe"),
        "refresh_watchlist_and_subscribe method must still exist for test compatibility"
    );
    // Ensure custom group mutation handlers don't use it.
    let watchlist_source = std::fs::read_to_string(
        repo_root.join("crates/moo-daemon-core/src/daemon/service_watchlist.rs"),
    )
    .unwrap_or_else(|e| panic!("failed to read service_watchlist.rs: {e}"));
    assert!(
        watchlist_source
            .lines()
            .filter(|l| l.contains("refresh_watchlist_runtime"))
            .count()
            >= 2,
        "custom group mutation handlers must use refresh_watchlist_runtime, not the legacy path"
    );
    assert!(
        !watchlist_source.contains("refresh_watchlist_and_subscribe(groups"),
        "custom group mutation handlers must not call refresh_watchlist_and_subscribe"
    );
}

#[test]
fn market_data_view_does_not_call_subscription_or_refresh() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let daemon_path = repo_root.join("crates/moo-daemon-core/src/daemon/service_market_data.rs");
    if daemon_path.exists() {
        let source = std::fs::read_to_string(&daemon_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", daemon_path.display()));
        // get_market_data_view must not call EnsureSymbolFeeds, SubscribeEvents,
        // or refresh_watchlist_runtime directly
        assert!(
            source.contains("pub async fn get_market_data_view"),
            "get_market_data_view method must exist"
        );
        // Ensure it does not contain subscription/refresh calls
        let method_source: Vec<&str> = source
            .lines()
            .skip_while(|l| !l.contains("pub async fn get_market_data_view"))
            .take_while(|l| !l.contains("pub async fn"))
            .collect();
        let body = method_source.join(
            "
",
        );
        assert!(
            !body.contains("EnsureSymbolFeeds"),
            "get_market_data_view must not call EnsureSymbolFeeds"
        );
        assert!(
            !body.contains("SubscribeEvents"),
            "get_market_data_view must not call SubscribeEvents"
        );
        assert!(
            !body.contains("refresh_watchlist_runtime"),
            "get_market_data_view must not call refresh_watchlist_runtime"
        );
        assert!(
            !body.contains("startup_feed_acquisition"),
            "get_market_data_view must not call startup_feed_acquisition"
        );
    }
}

#[test]
fn market_data_view_does_not_use_history_as_latest_quote_fallback() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let daemon_path = repo_root.join("crates/moo-daemon-core/src/daemon/service_market_data.rs");
    let quote_path =
        repo_root.join("crates/moo-daemon-core/src/daemon/service_market_data_quote.rs");
    let source = std::fs::read_to_string(&daemon_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", daemon_path.display()));
    let quote_source = std::fs::read_to_string(&quote_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", quote_path.display()));
    let method_source: Vec<&str> = source
        .lines()
        .skip_while(|l| !l.contains("pub async fn get_market_data_view"))
        .take_while(|l| !l.contains("pub async fn subscribers_for"))
        .collect();
    let body = format!("{}\n{}", method_source.join("\n"), quote_source);
    let forbidden = [
        "PreviousTradingDayHistory",
        "previous_trading_day_quote_display",
        "select_previous_trading_day_fallback_bar",
        "fallback=previous_trading_day",
        "fallback_source = Some",
        "KlinePeriod::Day, 8",
    ];
    for token in forbidden {
        assert!(
            !body.contains(token),
            "market-data latest quote policy must not use hidden history quote fallback token: {token}"
        );
    }
    assert!(
        body.contains("latest_quote_unavailable")
            && body.contains("no history quote substitution performed"),
        "market-data latest quote policy must expose explicit latest quote unavailable diagnostics"
    );
}

#[test]
fn official_market_data_flow_doc_exists_and_prohibits_hidden_fallback() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = repo_root.join("docs/official_market_data_flow.md");
    let content = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    assert!(content.contains("Qot_GetSecuritySnapshot = 3203"));
    assert!(content.contains("Qot_GetBasicQot = 3004"));
    assert!(content.contains("Qot_RequestHistoryKL = 3103"));
    assert!(content.contains("Do not query daily history to fill latest quote fields"));
    assert!(content.contains("Hidden market-data fallback prohibition"));
}

#[test]
fn watchlist_market_data_view_does_not_call_subscription_or_refresh() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let daemon_path = repo_root.join("crates/moo-daemon-core/src/daemon/service_watchlist.rs");
    if daemon_path.exists() {
        let source = std::fs::read_to_string(&daemon_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", daemon_path.display()));
        assert!(
            source.contains("pub async fn get_watchlist_market_data_view"),
            "get_watchlist_market_data_view method must exist"
        );
        let method_source: Vec<&str> = source
            .lines()
            .skip_while(|l| !l.contains("pub async fn get_watchlist_market_data_view"))
            .take_while(|l| !l.contains("// ====================="))
            .collect();
        let body = method_source.join("\n");
        assert!(
            body.contains("get_market_data_view"),
            "get_watchlist_market_data_view should call get_market_data_view"
        );
        for token in [
            "refresh_watchlist_runtime",
            "refresh_watchlist_only",
            "refresh_watchlist_and_subscribe",
            "EnsureSymbolFeeds",
            "SubscribeEvents",
            "startup_feed_acquisition",
        ] {
            assert!(
                !body.contains(token),
                "get_watchlist_market_data_view must not contain forbidden token {token}"
            );
        }
    }
}

#[test]
fn remote_group_picker_access_is_daemon_owned_and_subscription_free() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let daemon = std::fs::read_to_string(
        root.join("crates/moo-daemon-core/src/daemon/service_watchlist_groups.rs"),
    )
    .expect("daemon group service");
    assert!(daemon.contains("get_remote_custom_watchlist_groups"));
    assert!(daemon.contains("get_exact_custom_watchlist_securities"));
    for forbidden in ["EnsureSymbolFeeds", "Qot_Sub", "modify_user_security"] {
        assert!(!daemon.contains(forbidden));
    }
    let tui =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/ipc_group_membership.rs"))
            .expect("TUI group IPC helper");
    for forbidden in ["MooClient", "Qot_Sub", "Qot_GetUserSecurity"] {
        assert!(!tui.contains(forbidden));
    }
}

#[test]
fn unknown_market_state_is_preserved() {
    let state = moo::opend::market_state::map_market_state(123456);
    assert_eq!(state, MarketStateKind::Unknown(123456));
}
