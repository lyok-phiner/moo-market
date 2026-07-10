use std::{fs, path::Path};

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn tui_runtime_module_paths() -> Vec<std::path::PathBuf> {
    let root = repo_root();
    vec![
        root.join("src/bin/moo-tui.rs"),
        root.join("src/tui/app.rs"),
        root.join("src/tui/app_actions.rs"),
        root.join("src/tui/app_filter.rs"),
        root.join("src/tui/app_group_picker.rs"),
        root.join("src/tui/app_reload.rs"),
        root.join("src/tui/input.rs"),
        root.join("src/tui/ipc.rs"),
        root.join("src/tui/model.rs"),
        root.join("src/tui/model_build.rs"),
        root.join("src/tui/model_format.rs"),
        root.join("src/tui/model_types.rs"),
        root.join("src/tui/render.rs"),
        root.join("src/tui/render_detail.rs"),
        root.join("src/tui/preferences.rs"),
    ]
}

#[test]
fn tui_binary_exists() {
    assert!(repo_root().join("src/bin/moo-tui.rs").exists());
}

#[test]
fn tui_modules_use_no_opend_imports() {
    let paths = tui_runtime_module_paths();
    let forbidden = ["crate::opend", "moo::opend", "OpendRequester", "MooClient"];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} contains forbidden token {token}",
                path.display()
            );
        }
    }
}

#[test]
fn daemon_runtime_modules_do_not_import_tui() {
    let root = repo_root();
    let paths = [
        root.join("src/daemon/service.rs"),
        root.join("src/daemon/lifecycle.rs"),
        root.join("src/daemon/lifecycle_config.rs"),
        root.join("src/daemon/lifecycle_socket.rs"),
        root.join("src/daemon/runtime_policy_time.rs"),
        root.join("src/daemon/watchlist_cache.rs"),
        root.join("src/daemon/watchlist_custom_groups.rs"),
        root.join("src/daemon/watchlist_ignore.rs"),
        root.join("src/daemon/watchlist_selection.rs"),
        root.join("src/daemon/watchlist_validation.rs"),
        root.join("src/ipc/handlers.rs"),
        root.join("src/ipc/handlers_custom_groups.rs"),
        root.join("src/ipc/handlers_status.rs"),
        root.join("src/ipc/handlers_watchlist.rs"),
        root.join("src/bin/moo-daemon.rs"),
    ];

    for path in paths {
        let source = read(&path);
        assert!(
            !source.contains("crate::tui") && !source.contains("moo::tui"),
            "{} must not import TUI modules",
            path.display()
        );
    }
}

#[test]
fn tui_modules_do_not_call_unapproved_mutating_ipc_requests() {
    let paths = tui_runtime_module_paths();
    // Phase 282 intentionally allows SubscribeEvents + EnsureSymbolFeeds from
    // src/tui/ipc.rs only, so the TUI can receive live BasicQuote pushes for
    // visible watchlist rows without calling OpenD directly or changing IPC.
    let forbidden = ["RefreshWatchlist"];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} must not reference mutating IPC request {token}",
                path.display()
            );
        }
    }
}

#[test]
fn tui_has_no_polling_timer_loop() {
    let path = repo_root().join("src/tui/app.rs");
    let source = read(&path);
    let forbidden = ["tokio::time::interval", "std::thread::sleep", "sleep("];
    for token in forbidden {
        assert!(
            !source.contains(token),
            "{} must not contain polling/timer token {token}",
            path.display()
        );
    }
}

#[test]
fn tui_does_not_compute_local_change_or_change_rate() {
    let paths = tui_runtime_module_paths();
    let forbidden = [
        "cur_price -",
        "- quote.last_close_price",
        "/ quote.last_close_price",
        "priceSpread",
    ];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} must not contain local quote calculation token {token}",
                path.display()
            );
        }
    }
}

#[test]
fn tui_baseline_doc_exists() {
    let path = repo_root().join("docs/tui_read_only_client_baseline.md");
    assert!(
        path.exists(),
        "TUI baseline doc must exist at docs/tui_read_only_client_baseline.md"
    );
}

#[test]
fn tui_layout_status_bar_acceptance_helper_exists() {
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase207_tui_layout_status_bar_acceptance.sh"))
        .unwrap_or_else(|| {
            repo_root().join("../scripts/phase207_tui_layout_status_bar_acceptance.sh")
        });
    assert!(
        alt_path.exists(),
        "Phase 207 helper script must exist at scripts/phase207_tui_layout_status_bar_acceptance.sh"
    );
}

#[test]
fn tui_previous_day_fallback_acceptance_helper_exists() {
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase208_closed_market_previous_day_fallback_acceptance.sh"))
        .unwrap_or_else(|| {
            repo_root()
                .join("../scripts/phase208_closed_market_previous_day_fallback_acceptance.sh")
        });
    assert!(
        alt_path.exists(),
        "Phase 208 helper script must exist at scripts/phase208_closed_market_previous_day_fallback_acceptance.sh"
    );
}

#[test]
fn tui_previous_day_fallback_date_acceptance_helper_exists() {
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase209_previous_trading_day_fallback_date_acceptance.sh"))
        .unwrap_or_else(|| {
            repo_root().join("../scripts/phase209_previous_trading_day_fallback_date_acceptance.sh")
        });
    assert!(
        alt_path.exists(),
        "Phase 209 helper script must exist at scripts/phase209_previous_trading_day_fallback_date_acceptance.sh"
    );
}

#[test]
fn tui_market_snapshot_latest_quote_acceptance_helper_exists() {
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase210_market_snapshot_latest_quote_acceptance.sh"))
        .unwrap_or_else(|| {
            repo_root().join("../scripts/phase210_market_snapshot_latest_quote_acceptance.sh")
        });
    assert!(
        alt_path.exists(),
        "Phase 210 helper script must exist at scripts/phase210_market_snapshot_latest_quote_acceptance.sh"
    );
}

#[test]
fn tui_official_market_data_flow_acceptance_helper_exists() {
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase211_official_market_data_flow_fallback_audit.sh"))
        .unwrap_or_else(|| {
            repo_root().join("../scripts/phase211_official_market_data_flow_fallback_audit.sh")
        });
    assert!(
        alt_path.exists(),
        "Phase 211 helper script must exist at scripts/phase211_official_market_data_flow_fallback_audit.sh"
    );
}

#[test]
fn tui_preferences_acceptance_helper_exists() {
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase206_tui_preferences_acceptance.sh"))
        .unwrap_or_else(|| repo_root().join("../scripts/phase206_tui_preferences_acceptance.sh"));
    assert!(
        alt_path.exists(),
        "Phase 206 helper script must exist at scripts/phase206_tui_preferences_acceptance.sh"
    );
}

#[test]
fn tui_symbol_filter_acceptance_helper_exists() {
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase204_tui_symbol_filter_acceptance.sh"))
        .unwrap_or_else(|| repo_root().join("../scripts/phase204_tui_symbol_filter_acceptance.sh"));
    assert!(
        alt_path.exists(),
        "Phase 204 helper script must exist at scripts/phase204_tui_symbol_filter_acceptance.sh"
    );
}

#[test]
fn tui_launch_options_acceptance_helper_exists() {
    let path = repo_root().join("../scripts/phase202_tui_launch_options_acceptance.sh");
    // Script lives at project root, outside the code/ worktree
    let alt_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("scripts/phase202_tui_launch_options_acceptance.sh"))
        .unwrap_or_else(|| path);
    assert!(
        alt_path.exists(),
        "Phase 202 helper script must exist at scripts/phase202_tui_launch_options_acceptance.sh"
    );
}

#[test]
fn tui_acceptance_checklist_exists() {
    let path = repo_root().join("docs/tui_acceptance_checklist.md");
    assert!(
        path.exists(),
        "TUI acceptance checklist must exist at docs/tui_acceptance_checklist.md"
    );
}

#[test]
fn tui_ipc_surface_is_read_only() {
    let path = repo_root().join("src/tui/ipc.rs");
    let source = read(&path);
    let live_source = read(&repo_root().join("src/tui/ipc_live.rs"));
    // Verify the three accepted IPC requests are built
    assert!(
        source.contains("IpcRequest::GetStatus"),
        "tui/ipc.rs must build GetStatus requests"
    );
    assert!(
        source.contains("IpcRequest::GetWatchlistMarketDataView"),
        "tui/ipc.rs must build GetWatchlistMarketDataView requests"
    );
    assert!(
        source.contains("IpcRequest::GetWatchlistGroups"),
        "tui/ipc.rs must build GetWatchlistGroups requests"
    );
    // Verify no forbidden IPC requests are built.
    // Phase 282 permits IpcRequest::SubscribeEvents and
    // IpcRequest::EnsureSymbolFeeds in this module only for live, daemon-owned
    // BasicQuote updates of visible rows. Raw Subscribe/Unsubscribe remain forbidden.
    assert!(
        live_source.contains("IpcRequest::SubscribeEvents"),
        "src/tui/ipc.rs must subscribe to daemon IPC events for live refresh"
    );
    assert!(
        live_source.contains("IpcRequest::EnsureSymbolFeeds"),
        "src/tui/ipc.rs must ensure BasicQuote feed leases for visible rows"
    );
    let forbidden = [
        "IpcRequest::Subscribe {",
        "IpcRequest::Unsubscribe {",
        "IpcRequest::RefreshWatchlist",
        "IpcRequest::GetSnapshot",
        "IpcRequest::AddToWatchlist",
        "IpcRequest::RemoveFromWatchlist",
        "IpcRequest::ListCustomGroups",
        "IpcRequest::AddSymbolsToCustomGroup",
        "IpcRequest::RemoveSymbolsFromCustomGroup",
        "IpcRequest::GetCustomGroupSymbols",
        "IpcRequest::SetCustomGroupSymbols",
    ];
    for token in forbidden {
        assert!(
            !source.contains(token),
            "src/tui/ipc.rs must not contain forbidden IPC request {token}"
        );
    }
}

#[test]
fn tui_header_no_long_command_prompt_list_in_render_source() {
    let path = repo_root().join("src/tui/render.rs");
    let source = read(&path);
    assert!(!source.contains(&format!("{}{}", "q quit", "  r reload")));
    assert!(!source.contains(&format!("{}{}", "s status", "  g groups")));
    assert!(!source.contains(&format!("{}{}", "/ filter", "  c clear")));
}

#[test]
fn tui_does_not_compute_local_indicators_or_rankings() {
    let paths = tui_runtime_module_paths();
    let forbidden = [
        "moving_average",
        "top_mover",
        "top movers",
        "ranking",
        "rankings",
        "relative_strength",
        "signal_generator",
        "rsi(",
        "ema(",
        "sma(",
    ];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} must not contain local indicator/ranking token {token}",
                path.display()
            );
        }
    }
}
