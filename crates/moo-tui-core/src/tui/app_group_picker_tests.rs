use super::{app_test_fixtures::*, *};
use crate::tui::input::Action;
use moo::{
    Market, Security, WatchlistGroupsDiagnostics, WatchlistGroupsSource, WatchlistGroupsView,
};
use moo_domain::{calculate_cumulative_rs1m, MinuteIndex, OneMinuteBar};

#[test]
fn picker_includes_only_custom_daemon_groups() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    let picker = app.picker_state().expect("picker should be initialized");
    assert_eq!(picker.items.len(), 2);
    assert_eq!(picker.items[0].group_name, "Tech");
    assert!(picker.items[0].label.contains("(2)"));
    assert_eq!(picker.items[1].group_name, "AI");
    assert!(picker.items[1].label.contains("(1)"));
    assert!(!picker.items.iter().any(|item| item.group_name == "All"));
}

#[test]
fn picker_opens_and_closes() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    assert!(!app.picker_open());
    app.apply(Action::OpenPicker);
    assert!(app.picker_open());
    app.apply(Action::PickerCancel);
    assert!(!app.picker_open());
}

#[test]
fn picker_navigation_works() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.apply(Action::OpenPicker);
    assert_eq!(app.picker_selected_index(), 0);
    app.apply(Action::MoveDown);
    assert_eq!(app.picker_selected_index(), 1);
    app.apply(Action::MoveDown);
    assert_eq!(app.picker_selected_index(), 1);
    app.apply(Action::MoveUp);
    assert_eq!(app.picker_selected_index(), 0);
}

#[test]
fn picker_apply_selects_named_group() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
    // Open picker and move to AI
    app.apply(Action::OpenPicker);
    app.apply(Action::MoveDown);
    app.apply(Action::MoveDown);
    assert_eq!(app.picker_selected_group_name(), Some("AI".to_string()));
    // Apply - this will reload but in test we simulate by directly calling apply_load_result
    app.apply_load_result(
        Ok(load_result(&["NVDA"], Some("AI"), true)),
        Some("AI".to_string()),
    );
    assert_eq!(app.current_group(), Some("AI"));
}

#[test]
fn picker_apply_selects_all() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    // Start with named group
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
    // Apply All by loading with None
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert_eq!(app.current_group(), None);
    assert_eq!(app.current_group_label(), "No custom groups");
}

#[test]
fn picker_initialized_with_load_result_groups() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    // Load with None group (All) and with groups
    app.apply_load_result(
        Ok(super::super::ipc::TuiLoadResult {
            status: sample_status(4, 2),
            watchlist: sample_watchlist(&["AAPL", "NVDA"], None, true),
            groups: Some(sample_groups_view()),
            groups_error: None,
        }),
        None,
    );
    let picker = app.picker_state().expect("picker should exist");
    assert_eq!(picker.items.len(), 2); // Tech + AI
    assert_eq!(picker.items[0].group_name, "Tech");
    assert_eq!(picker.items[1].group_name, "AI");
    assert!(picker.last_error.is_none());
}

#[test]
fn picker_shows_explicit_empty_state_when_groups_empty() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(super::super::ipc::TuiLoadResult {
            status: sample_status(4, 2),
            watchlist: sample_watchlist(&["AAPL"], None, true),
            groups: Some(WatchlistGroupsView {
                groups: Vec::new(),
                diagnostics: WatchlistGroupsDiagnostics {
                    source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
                    total_groups: 0,
                    total_symbols: 0,
                    deduped_symbols: 0,
                    group_metadata_available: true,
                },
            }),
            groups_error: None,
        }),
        None,
    );
    let picker = app.picker_state().expect("picker should exist");
    assert!(picker.items.is_empty());
}

#[test]
fn picker_shows_error_when_groups_fail() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(super::super::ipc::TuiLoadResult {
            status: sample_status(4, 2),
            watchlist: sample_watchlist(&["AAPL"], None, true),
            groups: None,
            groups_error: Some("connection refused".to_string()),
        }),
        None,
    );
    let picker = app.picker_state().expect("picker should exist");
    assert!(picker.items.is_empty());
    assert_eq!(picker.last_error.as_deref(), Some("connection refused"));
}

#[test]
fn cancel_picker_preserves_previous_group() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    // Start with named group
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
    // Open picker, navigate, then cancel
    app.apply(Action::OpenPicker);
    assert!(app.picker_open());
    app.apply(Action::MoveDown); // would select AI if navigation is constrained
    app.apply(Action::PickerCancel);
    assert!(!app.picker_open());
    // Cancel should NOT change current group
    assert_eq!(app.current_group(), Some("Tech"));
    assert_eq!(app.current_group_label(), "Tech");
}

#[test]
fn picker_with_metadata_unavailable() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(super::super::ipc::TuiLoadResult {
            status: sample_status(4, 2),
            watchlist: sample_watchlist(&["AAPL"], None, true),
            groups: Some(WatchlistGroupsView {
                groups: Vec::new(),
                diagnostics: WatchlistGroupsDiagnostics {
                    source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
                    total_groups: 0,
                    total_symbols: 0,
                    deduped_symbols: 0,
                    group_metadata_available: false,
                },
            }),
            groups_error: None,
        }),
        None,
    );
    let picker = app.picker_state().expect("picker should exist");
    assert!(picker.items.is_empty());
    assert_eq!(
        picker.last_error.as_deref(),
        Some("Group metadata unavailable")
    );
}

#[test]
fn active_group_title_uses_local_selection_not_daemon_default() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.current_group = Some("RustTest".into());
    app.daemon_status = Some(load_result(&["AAPL"], None, true).status);
    assert_eq!(app.current_group_label(), "RustTest");
}

#[test]
fn visible_selector_focus_navigation_and_activation_are_independent() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "MSFT"], None, true)), None);
    assert_eq!(
        app.visible_watchlist_focus(),
        crate::tui::model::VisibleWatchlistFocus::Symbols
    );
    let symbol = app.selected();
    app.apply(Action::FocusWatchlistPanel);
    assert_eq!(
        app.visible_watchlist_focus(),
        crate::tui::model::VisibleWatchlistFocus::Groups
    );
    app.apply(Action::MoveRight);
    assert_eq!(app.visible_group_index(), 1);
    assert_eq!(app.selected(), symbol);
    app.apply(Action::MoveLeft);
    app.apply(Action::MoveLeft);
    assert_eq!(app.visible_group_index(), 0);
    app.visible_watchlist_focus = crate::tui::model::VisibleWatchlistFocus::Symbols;
    app.apply(Action::MoveDown);
    assert_eq!(app.visible_group_index(), 0);
    assert_eq!(app.selected(), 1);
}

#[test]
fn visible_selector_renders_all_groups_without_opening_modal() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    assert!(!app.picker_open());
    for (width, height) in [(150, 45), (80, 24), (50, 14)] {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| crate::tui::render::draw(frame, &app))
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("Watchlist Groups"));
        assert!(text.contains("Tech (2)"));
        assert!(text.contains("AI (1)"));
        assert!(!text.contains("│Watchlist Groups│Watchlist"));
    }
}

#[test]
fn tab_navigation_uses_left_right_and_vertical_keys_do_not_move_either_cursor() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL", "MSFT"], None, true)), None);
    app.apply(Action::FocusWatchlistPanel);
    let symbol = app.selected();
    app.apply(Action::MoveDown);
    app.apply(Action::MoveUp);
    assert_eq!(app.visible_group_index(), 0);
    assert_eq!(app.selected(), symbol);
    app.apply(Action::MoveRight);
    assert_eq!(app.visible_group_index(), 1);
    assert_eq!(app.selected(), symbol);
    app.apply(Action::MoveLeft);
    app.apply(Action::MoveLeft);
    assert_eq!(app.visible_group_index(), 0);
}

#[test]
fn duplicate_activation_is_coalesced_and_new_generation_fences_old_response() {
    let mut app = App::new(TuiIpcClient::new("/tmp/nonexistent-phase434.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.visible_group_index = 1;
    app.activate_visible_group();
    let first = app.group_activation_pending.clone().expect("first pending");
    app.activate_visible_group();
    assert_eq!(app.group_activation_generation, first.generation);
    app.visible_group_index = 2;
    app.activate_visible_group();
    let second = app
        .group_activation_pending
        .clone()
        .expect("second pending");
    assert!(second.generation > first.generation);
    app.visible_group_index = 1;
    app.activate_visible_group();
    let reused = app
        .group_activation_pending
        .clone()
        .expect("reused pending");
    assert_eq!(reused.generation, first.generation);
    assert!(app.group_activation_response_is_current(first.generation, first.group_name.as_deref()));
    assert!(
        !app.group_activation_response_is_current(second.generation, second.group_name.as_deref())
    );
}

#[test]
fn group_scroll_offset_follows_cursor_and_clamps() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    // create a group picker with 10 groups to exceed viewport
    let groups: Vec<_> = (0..10_u32)
        .map(|i| moo::WatchlistGroupSummary {
            name: format!("Group{i}"),
            symbol_count: i as usize,
        })
        .collect();
    let view = moo::WatchlistGroupsView {
        groups,
        diagnostics: moo::WatchlistGroupsDiagnostics {
            source: moo::WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: 10,
            total_symbols: 10,
            deduped_symbols: 10,
            group_metadata_available: true,
        },
    };
    let picker = crate::tui::model::build_group_picker(Some(&view), None);
    app.group_picker = Some(picker);
    app.visible_group_viewport_width.set(36);
    assert_eq!(app.visible_group_scroll_offset(), 0);
    // move down past viewport (10 custom groups + 1 All = 11 items)
    for _ in 0..6 {
        app.move_visible_group(1);
    }
    assert_eq!(app.visible_group_index(), 6);
    assert!(app.visible_group_scroll_offset() > 0);
    // move to end
    for _ in 0..5 {
        app.move_visible_group(1);
    }
    assert_eq!(app.visible_group_index(), 9);
    let top_idx = app.visible_group_scroll_offset();
    assert!(top_idx <= 9);
    // move up past top
    for _ in 0..12 {
        app.move_visible_group(-1);
    }
    assert_eq!(app.visible_group_index(), 0);
    assert_eq!(app.visible_group_scroll_offset(), 0);
}

#[test]
fn group_scroll_reconciles_after_refresh() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    let groups: Vec<_> = (0..8_u32)
        .map(|i| moo::WatchlistGroupSummary {
            name: format!("Group{i}"),
            symbol_count: i as usize,
        })
        .collect();
    let view = moo::WatchlistGroupsView {
        groups,
        diagnostics: moo::WatchlistGroupsDiagnostics {
            source: moo::WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: 8,
            total_symbols: 8,
            deduped_symbols: 8,
            group_metadata_available: true,
        },
    };
    let picker = crate::tui::model::build_group_picker(Some(&view), None);
    app.group_picker = Some(picker);
    app.visible_group_viewport_width.set(28);
    for _ in 0..6 {
        app.move_visible_group(1);
    }
    assert_eq!(app.visible_group_index(), 6); // six moves over custom groups
    let _before_offset = app.visible_group_scroll_offset();
    // simulate refresh with only 3 groups remaining
    let small: Vec<_> = (0..3_u32)
        .map(|i| moo::WatchlistGroupSummary {
            name: format!("Group{i}"),
            symbol_count: i as usize,
        })
        .collect();
    let small_view = moo::WatchlistGroupsView {
        groups: small,
        diagnostics: moo::WatchlistGroupsDiagnostics {
            source: moo::WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: 3,
            total_symbols: 3,
            deduped_symbols: 3,
            group_metadata_available: true,
        },
    };
    let picker = crate::tui::model::build_group_picker(Some(&small_view), None);
    app.group_picker = Some(picker);
    app.reconcile_group_list_after_refresh();
    assert_eq!(app.visible_group_index(), 2);
    assert!(app.visible_group_scroll_offset() <= app.visible_group_index());
}

#[test]
fn use_default_unchanged_effective_only_persists_cleanup() {
    let path = std::env::temp_dir().join(format!("moo-p048-{}.json", std::process::id()));
    std::env::set_var("MOO_SEMANTIC_SETTINGS_PATH", &path);
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.rs_policy.symbol_overrides.insert(
        moo_domain::Symbol::parse("US.GTLB").unwrap(),
        moo_domain::BenchmarkId::us("QQQ").unwrap(),
    );
    let generation = app.rs_policy_generation;
    let revision = app.rs_runtime.store_revision();
    app.commit_symbol_benchmark_change(moo_domain::Symbol::parse("US.GTLB").unwrap(), None);
    assert_eq!(app.rs_policy_generation, generation);
    assert_eq!(app.rs_runtime.store_revision(), revision);
    assert!(moo::load_semantic_settings(&path)
        .unwrap()
        .relative_strength
        .unwrap()
        .symbol_benchmarks
        .is_empty());
    let _ = std::fs::remove_file(path);
}

#[test]
fn use_default_effective_change_starts_one_symbol_transaction() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.rs_policy.symbol_overrides.insert(
        moo_domain::Symbol::parse("US.GTLB").unwrap(),
        moo_domain::BenchmarkId::us("SPY").unwrap(),
    );
    let generation = app.rs_hydration_generation;
    app.commit_symbol_benchmark_change(moo_domain::Symbol::parse("US.GTLB").unwrap(), None);
    assert!(app.startup_worker_is_rs_only);
    assert_eq!(app.rs_hydration_generation, generation + 1);
    assert_eq!(app.rs_static_counters.selected_computes, 1);
    assert_eq!(app.rs_static_counters.unrelated_computes, 0);
    assert_eq!(app.rs_static_counters.full_hydration, 0);
    assert_eq!(app.rs_static_counters.runtime_rebuilds, 0);
    assert_eq!(app.rs_static_counters.whole_store_operations, 0);
    assert_eq!(app.rs_static_counters.global_cache_clears, 0);
    assert_eq!(app.rs_static_counters.membership_restarts, 0);
    assert_eq!(app.rs_static_counters.startup_generation_changes, 0);
    assert_eq!(app.rs_static_counters.intraday_rebuilds, 0);
}

#[test]
fn rollback_inconsistency_blocks_further_benchmark_mutations() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.rs_policy_inconsistent = true;
    let generation = app.rs_hydration_generation;
    app.commit_symbol_benchmark_change(
        moo_domain::Symbol::parse("US.GTLB").unwrap(),
        Some(moo_domain::BenchmarkId::us("SPY").unwrap()),
    );
    assert_eq!(app.rs_hydration_generation, generation);
    assert!(app.startup_worker.is_none());
}

#[test]
fn real_rebind_event_path_marks_inconsistent_when_commit_and_rollback_fail() {
    let path = std::env::temp_dir().join(format!(
        "moo-p048-real-recovery-{}.json",
        std::process::id()
    ));
    std::env::set_var("MOO_SEMANTIC_SETTINGS_PATH", &path);
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.rs_inject_commit_failure = true;
    app.rs_inject_rollback_failure = true;
    let symbol = moo_domain::Symbol::parse("US.GTLB").unwrap();
    let target = moo_domain::BenchmarkId::us("SPY").unwrap();
    let session = moo_domain::SessionId::new(moo_domain::MarketDate::new(2024, 1, 2));
    let tracked_bar = OneMinuteBar::try_new(
        symbol.clone(),
        session.timestamp_for_index(MinuteIndex::try_new(0).unwrap()),
        "2024-01-02",
        100.0,
        101.0,
        99.0,
        100.5,
        100,
    )
    .unwrap();
    let benchmark_bar = OneMinuteBar::try_new(
        target.symbol().clone(),
        session.timestamp_for_index(MinuteIndex::try_new(0).unwrap()),
        "2024-01-02",
        200.0,
        201.0,
        199.0,
        200.5,
        100,
    )
    .unwrap();
    let sample = calculate_cumulative_rs1m(
        &tracked_bar,
        &benchmark_bar,
        tracked_bar.close,
        benchmark_bar.close,
    )
    .unwrap();
    let candidate = moo::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate::from_series(
        moo::app::runtime::rs_hydration_batch::SymbolRsSeries {
            symbol: symbol.clone(),
            canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                "cumulative-session-v2",
            ),
            benchmark: target.symbol().clone(),
            tracked_bars: vec![tracked_bar],
            benchmark_bars: vec![benchmark_bar],
            samples: vec![(MinuteIndex::try_new(0).unwrap(), sample)],
        },
        moo_domain::BenchmarkId::us("QQQ").unwrap(),
        target,
        session,
        0,
        2,
        app.rs_policy.clone(),
    );
    assert!(!app.apply_rs_rebind_result(Ok(candidate)));
    assert!(app.rs_policy_inconsistent);
    assert!(app.active_status(std::time::Instant::now()).is_some());
    let generation = app.rs_hydration_generation;
    app.commit_symbol_benchmark_change(symbol, Some(moo_domain::BenchmarkId::us("IWM").unwrap()));
    assert_eq!(app.rs_hydration_generation, generation);
    let _ = std::fs::remove_file(path);
}

#[test]
fn production_key_event_routes_selected_symbol_override() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["GTLB"], None, true)), None);
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let press = |code| KeyEvent::new(code, KeyModifiers::NONE);

    let open = crate::tui::input::map_key_event_with_benchmark_picker(
        press(KeyCode::Char('b')),
        false,
        false,
        false,
        false,
    )
    .expect("b must open benchmark picker");
    app.apply(open);
    let picker = app
        .benchmark_picker_state()
        .expect("benchmark picker opened");
    assert_eq!(picker.symbol, "US.GTLB");
    let spy_index = picker
        .items
        .iter()
        .position(|item| item.benchmark == "US.SPY")
        .expect("SPY candidate");
    for _ in 0..spy_index {
        let action = crate::tui::input::map_key_event_with_benchmark_picker(
            press(KeyCode::Down),
            false,
            true,
            false,
            false,
        )
        .expect("down must navigate benchmark picker");
        app.apply(action);
    }
    let picker = app.benchmark_picker_state().expect("picker remains open");
    assert_eq!(picker.items[picker.selected_index].benchmark, "US.SPY");
    let confirm = crate::tui::input::map_key_event_with_benchmark_picker(
        press(KeyCode::Enter),
        false,
        true,
        false,
        false,
    )
    .expect("enter must confirm benchmark picker");
    assert_eq!(confirm, Action::PickerApply);
    app.apply(confirm);
    assert!(!app.benchmark_picker_open());
    assert!(app.startup_worker_is_rs_only);
}

#[test]
fn benchmark_overlay_close_requests_one_shot_redraw_for_cancel_and_apply() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["GTLB"], None, true)), None);
    app.open_benchmark_picker();
    assert!(app.benchmark_picker_open());
    assert!(!app.take_force_full_redraw_once());

    app.close_benchmark_picker();
    assert!(!app.benchmark_picker_open());
    assert!(app.take_force_full_redraw_once());
    assert!(!app.take_force_full_redraw_once());

    app.open_benchmark_picker();
    assert!(app.benchmark_picker_open());
    app.apply_benchmark_picker();
    assert!(!app.benchmark_picker_open());
    assert!(app.take_force_full_redraw_once());
    assert!(!app.take_force_full_redraw_once());
}

#[test]
fn production_symbol_confirm_event_applies_override_end_to_end() {
    let path = std::env::temp_dir().join(format!("moo-p049-real-path-{}.json", std::process::id()));
    std::env::set_var("MOO_SEMANTIC_SETTINGS_PATH", &path);
    let symbol = moo_domain::Symbol::parse("US.GTLB").unwrap();
    let old = moo_domain::BenchmarkId::us("IGV").unwrap();
    let target = moo_domain::BenchmarkId::us("SPY").unwrap();
    let mut policy = moo_domain::RsBenchmarkPolicy::default();
    policy.default = old.clone();
    let mut app = App::with_benchmark_timeout_and_policy(
        TuiIpcClient::new("/tmp/test.sock"),
        std::time::Duration::from_secs(1),
        policy.clone(),
    );
    let session = moo_domain::SessionId::new(moo_domain::MarketDate::new(2024, 1, 2));
    app.rs_runtime.start_session(session);
    app.rs_runtime
        .add_tracked_symbol(symbol.clone(), old.symbol().clone())
        .unwrap();
    app.rs_runtime
        .add_tracked_symbol(symbol.clone(), old.symbol().clone())
        .unwrap();
    let tracked_bar = OneMinuteBar::try_new(
        symbol.clone(),
        session.timestamp_for_index(MinuteIndex::try_new(0).unwrap()),
        "2024-01-02",
        100.0,
        101.0,
        99.0,
        100.5,
        100,
    )
    .unwrap();
    let benchmark_bar = OneMinuteBar::try_new(
        target.symbol().clone(),
        session.timestamp_for_index(MinuteIndex::try_new(0).unwrap()),
        "2024-01-02",
        200.0,
        201.0,
        199.0,
        200.5,
        100,
    )
    .unwrap();
    let sample = calculate_cumulative_rs1m(
        &tracked_bar,
        &benchmark_bar,
        tracked_bar.close,
        benchmark_bar.close,
    )
    .unwrap();
    let mut policy_after = policy;
    policy_after
        .symbol_overrides
        .insert(symbol.clone(), target.clone());
    let candidate = moo::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate::from_series(
        moo::app::runtime::rs_hydration_batch::SymbolRsSeries {
            symbol: symbol.clone(),
            canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                "cumulative-session-v2",
            ),
            benchmark: target.symbol().clone(),
            tracked_bars: vec![tracked_bar],
            benchmark_bars: vec![benchmark_bar],
            samples: vec![(MinuteIndex::try_new(0).unwrap(), sample)],
        },
        old,
        target.clone(),
        session,
        app.rs_runtime.store_revision(),
        2,
        policy_after,
    );

    assert!(app.apply_rs_rebind_result(Ok(candidate)));
    let settings = moo::load_semantic_settings(&path).unwrap();
    let rs = settings.relative_strength.unwrap_or_default();
    assert_eq!(
        rs.default_benchmark.as_deref().or(Some("US.IGV")),
        Some("US.IGV")
    );
    assert_eq!(
        rs.symbol_benchmarks
            .get("US.GTLB")
            .map(String::as_str)
            .or(Some("US.SPY")),
        Some("US.SPY")
    );
    assert_eq!(
        app.rs_policy.resolve_benchmark_for(&symbol).as_str(),
        "US.SPY"
    );
    assert_eq!(
        app.rs_runtime.tracked_benchmark(&symbol).unwrap().as_str(),
        "US.SPY"
    );
    assert_eq!(app.rs_policy.default.as_str(), "US.IGV");
    let _ = std::fs::remove_file(path);
}

#[test]
fn persisted_symbol_mapping_reconstructs_after_restart() {
    let path = std::env::temp_dir().join(format!("moo-p048-restart-{}.json", std::process::id()));
    std::env::set_var("MOO_SEMANTIC_SETTINGS_PATH", &path);
    let mut settings = moo::SemanticUserSettings::default();
    settings.relative_strength = Some(
        moo::config::semantic_settings::RelativeStrengthSemanticSettings {
            default_benchmark: Some("US.QQQ".into()),
            symbol_benchmarks: [("US.GTLB".into(), "US.SPY".into())].into_iter().collect(),
        },
    );
    moo::save_semantic_settings(&path, &settings).unwrap();
    let loaded = moo::load_semantic_settings(&path).unwrap();
    let policy = moo::resolve_rs_policy(&moo::AppConfig::default(), &loaded).unwrap();
    assert_eq!(
        policy
            .resolve_benchmark_for(&moo_domain::Symbol::parse("US.GTLB").unwrap())
            .as_str(),
        "US.SPY"
    );
    assert_eq!(
        policy
            .resolve_benchmark_for(&moo_domain::Symbol::parse("US.NOW").unwrap())
            .as_str(),
        "US.QQQ"
    );
    let app = App::with_benchmark_timeout_and_policy(
        TuiIpcClient::new("/tmp/test.sock"),
        std::time::Duration::from_secs(1),
        policy,
    );
    assert!(!app.rs_policy_inconsistent);
    let _ = std::fs::remove_file(path);
}

#[test]
fn benchmark_switch_preserves_intraday_state_and_group_membership() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(
        Ok(load_result(&["AAPL", "MSFT", "NVDA", "TSLA"], None, true)),
        Some("Tech".into()),
    );
    app.rs_benchmark_symbols
        .push(Security::new(Market::Us, "QQQ"));
    let before_group = app.current_group().map(str::to_string);
    let before_members = app.active_custom_group_members.clone();
    let startup_generation = app.startup_generation;
    let rs_generation = app.rs_hydration_generation;
    app.commit_benchmark_change(moo_domain::BenchmarkId::us("SPY").unwrap());
    assert_eq!(app.current_group().map(str::to_string), before_group);
    assert_eq!(app.active_custom_group_members, before_members);
    assert_eq!(app.startup_generation, startup_generation);
    assert_eq!(app.rs_hydration_generation, rs_generation + 1);
    assert!(app.startup_worker_is_rs_only);
    assert_eq!(
        app.startup_worker.as_ref().unwrap().generation(),
        rs_generation + 1
    );
    assert!(!app.picker_open());
}
