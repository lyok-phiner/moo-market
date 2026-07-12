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
        root.join("src/tui/live_diagnostics.rs"),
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
    // Verify accepted interactive/probe IPC requests are built
    assert!(
        source.contains("IpcRequest::GetStatus"),
        "tui/ipc.rs must build GetStatus requests"
    );
    assert!(
        source.contains("IpcRequest::GetWatchlistView"),
        "tui/ipc.rs must build GetWatchlistView membership requests"
    );
    assert!(
        source.contains("IpcRequest::GetWatchlistMarketDataView"),
        "tui/ipc.rs may retain GetWatchlistMarketDataView for non-interactive probe compatibility"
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
fn interactive_tui_does_not_request_get_snapshot_or_watchlist_market_data_snapshot() {
    let app_reload = read(&repo_root().join("src/tui/app_reload.rs"));
    let app = read(&repo_root().join("src/tui/app.rs"));
    let interactive = format!("{app_reload}\n{app}");
    assert!(!interactive.contains("GetSnapshot"));
    assert!(!interactive.contains("GetWatchlistMarketDataView"));
    assert!(!interactive.contains("load_probe_snapshot"));
    assert!(interactive.contains("load_watchlist_membership"));
    assert!(interactive.contains("restart_live_updates_for_current_model"));
}

#[test]
fn interactive_tui_bootstrap_uses_membership_then_live_events() {
    let reload = read(&repo_root().join("src/tui/app_reload.rs"));
    let live = read(&repo_root().join("src/tui/ipc_live.rs"));
    assert!(reload.contains("build_pending_live_model"));
    assert!(reload.contains("LiveRowState::Pending"));
    assert!(live.contains("IpcRequest::SubscribeEvents"));
    assert!(live.contains("IpcRequest::EnsureSymbolFeeds"));
}

#[test]
fn tui_live_probe_uses_live_first_path_not_snapshot() {
    let probe = read(&repo_root().join("src/tui/live_probe.rs"));
    assert!(probe.contains("load_watchlist_membership"));
    assert!(probe.contains("live_event_diagnostics_snapshot"));
    assert!(probe.contains("total_symbol_updates"));
    assert!(!probe.contains("load_probe_snapshot"));
    assert!(!probe.contains("GetWatchlistMarketDataView"));
}

#[test]
fn data_integrity_module_uses_no_snapshot_or_ipc_schema() {
    let integrity = read(&repo_root().join("src/tui/data_integrity.rs"));
    assert!(integrity.contains("DataIntegrity"));
    assert!(integrity.contains("duplicate_events"));
    assert!(integrity.contains("gap_violations"));
    assert!(!integrity.contains("GetSnapshot"));
    assert!(!integrity.contains("IpcRequest"));
    assert!(!integrity.contains("DaemonStatus"));
}

#[test]
fn interactive_tui_quote_values_change_only_from_live_events() {
    let reload = read(&repo_root().join("src/tui/app_reload.rs"));
    let live_app = read(&repo_root().join("src/tui/app_live.rs"));
    assert!(reload.contains("last: \"--\".to_string()"));
    assert!(!reload.contains("format_display_price"));
    assert!(live_app.contains("apply_symbol_view_to_row"));
    assert!(live_app.contains("IpcEvent::SymbolViewUpdated"));
}

#[test]
fn interactive_tui_has_no_snapshot_timeout_fallback() {
    let live = read(&repo_root().join("src/tui/ipc_live.rs"));
    let app = read(&repo_root().join("src/tui/app_live.rs"));
    let source = format!("{live}\n{app}");
    assert!(!source.contains("GetSnapshot"));
    assert!(!source.contains("GetWatchlistMarketDataView"));
    assert!(!source.contains("load_probe_snapshot"));
}

#[test]
fn interactive_tui_live_reconnect_reuses_subscribe_and_ensure_without_snapshot() {
    let live = read(&repo_root().join("src/tui/ipc_live.rs"));
    assert!(live.contains("live_watchlist_reconnect_loop"));
    assert!(live.contains("TuiLiveUpdate::Reconnecting"));
    assert!(live.contains("build_subscribe_events_request()"));
    assert!(live.contains("build_ensure_basic_quote_request"));
    assert!(!live.contains("IpcRequest::GetSnapshot"));
    assert!(!live.contains("IpcRequest::GetWatchlistMarketDataView"));
    assert!(!live.contains("IpcRequest::ReleaseSymbolFeeds"));
}

#[test]
fn interactive_tui_exposes_bounded_live_event_diagnostics_without_schema_changes() {
    let diagnostics = read(&repo_root().join("src/tui/live_diagnostics.rs"));
    let render = read(&repo_root().join("src/tui/render.rs"));
    let helpers = read(&repo_root().join("src/tui/render_helpers.rs"));
    let source = format!("{render}\n{helpers}");
    assert!(diagnostics.contains("LiveEventDiagnostics"));
    assert!(diagnostics.contains("record_symbol_view"));
    assert!(diagnostics.contains("non_monotonic_updates"));
    assert!(diagnostics.contains("update_stall_state"));
    assert!(diagnostics.contains("is_stalled"));
    assert!(diagnostics.contains("stall_count"));
    assert!(source.contains("live_events={}"));
    assert!(source.contains("live_last_age_ms={}"));
    assert!(source.contains("live_max_gap_ms={}"));
    assert!(source.contains("LIVE_STALLED={}"));
    assert!(source.contains("live_health={}"));
    assert!(!diagnostics.contains("IpcRequest"));
}

#[test]
fn interactive_tui_has_health_state_machine_without_schema_changes() {
    let diagnostics = read(&repo_root().join("src/tui/live_diagnostics.rs"));
    let app_live = read(&repo_root().join("src/tui/app_live.rs"));
    assert!(diagnostics.contains("LiveSessionHealth"));
    assert!(diagnostics.contains("record_recovery_attempt"));
    assert!(diagnostics.contains("should_attempt_recovery"));
    assert!(app_live.contains("maybe_recover_from_stall"));
    assert!(app_live.contains("restart_live_updates_for_current_model"));
    assert!(!diagnostics.contains("IpcRequest"));
    assert!(!app_live.contains("GetSnapshot"));
    assert!(!app_live.contains("GetWatchlistMarketDataView"));
}

#[test]
fn interactive_tui_main_poll_integrates_stall_detection_without_snapshot_or_schema() {
    let app_live = read(&repo_root().join("src/tui/app_live.rs"));
    let diagnostics = read(&repo_root().join("src/tui/live_diagnostics.rs"));
    assert!(app_live.contains("update_stall_state"));
    assert!(!app_live.contains("GetSnapshot"));
    assert!(!app_live.contains("GetWatchlistMarketDataView"));
    assert!(!diagnostics.contains("DaemonStatus"));
    assert!(!diagnostics.contains("GetStatus"));
}

#[test]
fn interactive_tui_sustained_reload_cycles_use_membership_and_live_events_only() {
    let reload = read(&repo_root().join("src/tui/app_reload.rs"));
    let app = read(&repo_root().join("src/tui/app.rs"));
    let combined = format!("{reload}\n{app}");
    assert!(combined.contains("reload_for_group"));
    assert!(combined.contains("apply_membership_result"));
    assert!(combined.contains("restart_live_updates_for_current_model"));
    assert!(!combined.contains("GetWatchlistMarketDataView"));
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
fn workflow_preserves_live_first_boundary_and_no_auto_subscription_from_rank() {
    let workflow = read(&repo_root().join("src/tui/period_rank.rs"));
    let rank_render = read(&repo_root().join("src/tui/render_rank.rs"));
    let app_rank = read(&repo_root().join("src/tui/app_rank.rs"));
    let live = read(&repo_root().join("src/tui/ipc_live.rs"));
    assert!(workflow.contains("previous_successful_ranks"));
    assert!(!workflow.contains("IpcRequest"));
    assert!(!rank_render.contains("load_us_five_minute_gainers"));
    assert!(!rank_render.contains("EnsureSymbolFeeds"));
    assert!(app_rank.contains("RANK_REFRESH_INTERVAL"));
    assert!(!app_rank.contains("GetSnapshot"));
    assert!(!live.contains("PeriodRank"));
    assert!(!app_rank.contains("start_live_watchlist_updates"));
    assert!(!app_rank.contains("EnsureSymbolFeeds"));
}

#[test]
fn rank_refresh_hardening_adds_no_auto_watchlist_mutation() {
    let actions = read(&repo_root().join("src/tui/app_actions.rs"));
    let rank = read(&repo_root().join("src/tui/app_rank.rs"));
    assert!(actions.contains("Action::AddSelectedRankToWatchlist"));
    assert!(actions.contains("add_symbols_to_custom_group"));
    assert!(!rank.contains("add_symbols_to_custom_group"));
}

#[test]
fn rank_refresh_hardening_adds_no_snapshot_or_new_ipc_surface() {
    let rank = read(&repo_root().join("src/tui/app_rank.rs"));
    assert!(!rank.contains("GetSnapshot"));
    assert!(!rank.contains("GetWatchlistMarketDataView"));
    assert!(!rank.contains("IpcRequest"));
    assert!(!rank.contains("IpcResponse"));
}

#[test]
fn official_price_filtered_rank_has_no_local_post_filter_or_overfetch() {
    let opend = read(&repo_root().join("src/opend/period_rank.rs"));
    let daemon = read(&repo_root().join("src/daemon/service_period_rank.rs"));
    let tui = read(&repo_root().join("src/tui/app_rank.rs"));
    assert!(opend.contains("IndicatorType::Price"));
    assert!(opend.contains("includes: true"));
    assert!(!daemon.contains("current_price >="));
    assert!(!tui.contains("current_price >="));
    assert!(!opend.contains("US_FIVE_MINUTE_GAINERS_COUNT +"));
    assert!(!opend.contains("get_snapshot"));
    assert!(!opend.contains("get_basic_qot"));
}

#[test]
fn core_data_path_has_no_snapshot_or_polling() {
    for file in [
        "src/tui/app.rs",
        "src/tui/app_live.rs",
        "src/tui/app_reload.rs",
        "src/tui/core_symbols.rs",
        "src/tui/render_core_symbols.rs",
        "src/tui/ipc.rs",
    ] {
        let path = repo_root().join(file);
        if path.exists() {
            let source = read(&path);
            assert!(
                !source.contains("GetSnapshot"),
                "{} must not contain GetSnapshot",
                path.display()
            );
            assert!(
                !source.contains("GetBasicQuote"),
                "{} must not contain GetBasicQuote",
                path.display()
            );
        }
    }
}

#[test]
fn core_panel_uses_official_change_rate_no_local_calculation() {
    let core = read(&repo_root().join("src/tui/core_symbols.rs"));
    let render = read(&repo_root().join("src/tui/render_core_symbols.rs"));
    assert!(
        core.contains("change_percent"),
        "core must track change_percent"
    );

    assert!(
        !render.contains("cur_price"),
        "render must not use raw cur_price"
    );
    assert!(
        !core.contains("previous_close"),
        "no local previous_close calculation"
    );
}

#[test]
fn refresh_core_quotes_uses_get_symbol_view_only() {
    let app = read(&repo_root().join("src/tui/app.rs"));
    let ipc = read(&repo_root().join("src/tui/ipc.rs"));
    assert!(
        app.contains("refresh_core_quotes"),
        "refresh_core_quotes must exist"
    );
    assert!(
        app.contains("load_cached_symbol_view"),
        "must call load_cached_symbol_view"
    );
    assert!(
        ipc.contains("IpcRequest::GetSymbolView"),
        "load_cached_symbol_view must use GetSymbolView"
    );
    assert!(!app.contains("spawn("), "refresh must not spawn a task");
    assert!(
        !app.contains("interval("),
        "refresh must not be timer-based"
    );
    assert!(!app.contains("thread::sleep"), "refresh must not block");
}

#[test]
fn core_symbols_do_not_create_fake_watchlist_rank_or_snapshot_coupling() {
    let config = read(&repo_root().join("src/config/app_config.rs"));
    let feeds = read(&repo_root().join("src/daemon/service_feed_leases.rs"));
    let rank = read(&repo_root().join("src/tui/app_rank.rs"));
    assert_eq!(config.matches("US.SPY,US.QQQ,US.IWM,US.IWB").count(), 1);
    assert!(feeds.contains("FeedLeaseOwner::CoreSymbols"));
    assert!(!feeds.contains("GetSnapshot"));
    assert!(!feeds.contains("WatchlistGroup"));
    assert!(!rank.contains("core_symbols"));
}

#[test]
fn rank_refresh_hardening_preserves_watchlist_detail_ownership() {
    let rank = read(&repo_root().join("src/tui/app_rank.rs"));
    let actions = read(&repo_root().join("src/tui/app_actions.rs"));
    assert!(rank.contains("self.selected_security()"));
    assert!(!rank.contains("secondary_feeds ="));
    assert!(!actions.contains("rank_selected_detail"));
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

#[test]
fn renderer_does_not_mutate_relative_strength_engine() {
    let render_sources = [
        "src/tui/render.rs",
        "src/tui/render_helpers.rs",
        "src/tui/render_core_symbols.rs",
        "src/tui/render_rank.rs",
    ];
    for source in render_sources {
        let text = std::fs::read_to_string(source).unwrap();
        assert!(!text.contains("ingest_history"), "{source}");
        assert!(!text.contains("ingest_update"), "{source}");
        assert!(!text.contains("kline_view_to_minute_candle"), "{source}");
    }
}

#[test]
fn tui_relative_strength_ingestion_has_no_opend_dependency() {
    let text = std::fs::read_to_string("src/tui/relative_strength/ingestion.rs").unwrap();
    assert!(!text.contains("crate::opend"));
    assert!(text.contains("kline_view_to_minute_candle"));
}

#[test]
fn rs_graph_visualization_is_absent() {
    let forbidden = [
        "src/tui/render_rs_chart.rs",
        "src/tui/relative_strength/rs_braille.rs",
        "src/tui/relative_strength/rs_chart.rs",
        "src/tui/relative_strength/rs_scale.rs",
        "src/tui/relative_strength/rs_time_axis.rs",
    ];
    for path in forbidden {
        assert!(
            !repo_root().join(path).exists(),
            "{path} must remain removed"
        );
    }
    let source = read(&repo_root().join("src/tui/render.rs"));
    for token in [
        "render_rs_chart",
        "RsAreaChartModel",
        "BrailleCell",
        "RS_Y_SCALE_LEVELS_PP",
    ] {
        assert!(!source.contains(token), "render.rs contains {token}");
    }
}

#[test]
fn watchlist_mutation_worker_has_no_string_matching_error_classification() {
    let source = read(&repo_root().join("src/tui/watchlist_mutation.rs"));
    for pattern in [
        ".contains(\"connection",
        ".contains(\"refused",
        ".contains(\"broken pipe",
        ".contains(\"eof",
        ".contains(\"timed out",
        ".contains(\"timeout",
        ".contains(\"reset",
        ".contains(\"not connected",
        "to_lowercase()",
    ] {
        assert!(
            !source.contains(pattern),
            "watchlist_mutation.rs contains forbidden string-matching pattern: {pattern}"
        );
    }
}
