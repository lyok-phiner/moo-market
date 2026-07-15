use super::*;
use crate::{
    api::{IndustryConstituentQuote, IndustryDetailResult},
    tui::{
        input::{map_key_event, Action},
        model::{IndustryDetailFocus, IndustryDetailLoadState, IndustryDetailPageState, TuiPage},
    },
    IndustryMonitorEntry, Market, Security, UsIndustryDirectionalRankings,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn quote(symbol: &str) -> IndustryConstituentQuote {
    IndustryConstituentQuote {
        symbol: symbol.to_string(),
        name: format!("Name {symbol}"),
        last: 100.0,
        change_rate: 1.0,
    }
}

fn result(symbols: &[&str]) -> IndustryDetailResult {
    IndustryDetailResult {
        industry_code: "LIST2000".into(),
        industry_name: "Test Industry".into(),
        change_pct: Some(1.0),
        up_count: symbols.len(),
        down_count: 0,
        flat_count: 0,
        valid_count: symbols.len(),
        constituent_count: symbols.len(),
        top_gainers: Vec::new(),
        top_losers: Vec::new(),
        constituents: symbols.iter().map(|symbol| quote(symbol)).collect(),
        fetched_at: std::time::SystemTime::now(),
        stale: false,
        refresh_error: None,
        cache_hit: false,
        connection_generation: 0,
    }
}

fn detail_state(symbols: &[&str]) -> IndustryDetailPageState {
    let mut state = IndustryDetailPageState {
        industry_code: "LIST2000".into(),
        industry_name: "Test Industry".into(),
        load_state: IndustryDetailLoadState::Loading,
        request_generation: 1,
        origin_focus: MainPanelFocus::Industry,
        origin_selected_code: Some("LIST2000".into()),
        origin_logical_index: Some(2),
        detail_focus: IndustryDetailFocus::Gainers,
        selected_gainer_code: None,
        selected_gainer_index: None,
        selected_loser_code: None,
        selected_loser_index: None,
        selected_constituent_code: None,
        selected_constituent_index: None,
        constituent_scroll_offset: 0,
        is_refreshing: false,
        refresh_reason: None,
        last_refresh_started_at: None,
        last_refresh_completed_at: None,
        next_refresh_at: None,
        active_connection_generation: 0,
    };
    state.replace_result(result(symbols), 4);
    state
}

fn detail_app(symbols: &[&str]) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.page = TuiPage::IndustryDetail;
    app.industry_detail = Some(detail_state(symbols));
    app.set_industry_constituent_visible_rows(4);
    app
}

fn industry_entry(code: &str) -> IndustryMonitorEntry {
    IndustryMonitorEntry {
        plate: Security::new(Market::Us, code),
        plate_name: format!("Industry {code}"),
        last_price: Some(100.0),
        change_rate: 1.0,
        change_value: Some(1.0),
        raise_count: Some(1),
        fall_count: Some(0),
        equal_count: Some(0),
        market_update_time: None,
    }
}

fn rankings(codes: &[&str]) -> UsIndustryDirectionalRankings {
    UsIndustryDirectionalRankings {
        gainers: codes.iter().map(|code| industry_entry(code)).collect(),
        losers: Vec::new(),
        fetched_at: std::time::SystemTime::now(),
        source_count: codes.len(),
        valid_count: codes.len(),
        positive_count: codes.len(),
        negative_count: 0,
    }
}

fn dashboard_industry_app(codes: &[&str], selected: &str) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.us_industry_monitor
        .record_success(rankings(codes), std::time::Instant::now());
    app.main_panel_focus = MainPanelFocus::Industry;
    app.selected_industry_code = Some(selected.into());
    app
}

fn apply_key(app: &mut App, code: KeyCode) -> bool {
    let action = map_key_event(
        KeyEvent::new(code, KeyModifiers::NONE),
        app.picker_open(),
        app.show_help,
        app.manual_add_open(),
    )
    .expect("key should map");
    app.apply(action)
}

#[test]
fn loaded_result_selects_first_row_and_empty_result_clears_selection() {
    let state = detail_state(&["A", "B"]);
    assert_eq!(state.selected_constituent_code.as_deref(), Some("A"));
    assert_eq!(state.selected_constituent_index, Some(0));

    let empty = detail_state(&[]);
    assert_eq!(empty.selected_constituent_code, None);
    assert_eq!(empty.selected_constituent_index, None);
    assert_eq!(empty.constituent_scroll_offset, 0);
}

#[test]
fn row_navigation_clamps_and_keeps_selection_visible() {
    let mut state = detail_state(&["A", "B", "C", "D", "E", "F", "G"]);
    state.move_constituent_selection(-1, 3);
    assert_eq!(state.selected_constituent_index, Some(0));
    for _ in 0..20 {
        state.move_constituent_selection(1, 3);
    }
    assert_eq!(state.selected_constituent_index, Some(6));
    assert_eq!(state.selected_constituent_code.as_deref(), Some("G"));
    assert_eq!(state.constituent_scroll_offset, 4);
    assert!(6 >= state.constituent_scroll_offset);
    assert!(6 < state.constituent_scroll_offset + 3);
}

#[test]
fn page_navigation_uses_viewport_and_clamps_short_final_page() {
    let mut state = detail_state(&["A", "B", "C", "D", "E", "F", "G", "H", "I"]);
    state.move_constituent_selection(4, 4);
    assert_eq!(state.selected_constituent_index, Some(4));
    assert_eq!(state.constituent_scroll_offset, 1);
    state.move_constituent_selection(4, 4);
    assert_eq!(state.selected_constituent_index, Some(8));
    assert_eq!(state.constituent_scroll_offset, 5);
    state.move_constituent_selection(-4, 4);
    assert_eq!(state.selected_constituent_index, Some(4));
    assert_eq!(state.constituent_scroll_offset, 4);
}

#[test]
fn one_row_and_empty_navigation_are_safe_no_ops() {
    let mut one = detail_state(&["A"]);
    one.move_constituent_selection(100, 10);
    one.move_constituent_selection(-100, 10);
    assert_eq!(one.selected_constituent_index, Some(0));
    assert_eq!(one.constituent_scroll_offset, 0);

    let mut empty = detail_state(&[]);
    empty.move_constituent_selection(1, 10);
    assert_eq!(empty.selected_constituent_index, None);
    assert_eq!(empty.constituent_scroll_offset, 0);
}

#[test]
fn tab_cycle_retains_constituent_selection_and_scroll() {
    let mut app = detail_app(&["A", "B", "C", "D", "E", "F"]);
    app.apply(Action::TogglePanelFocus);
    assert_eq!(
        app.industry_detail.as_ref().unwrap().detail_focus,
        IndustryDetailFocus::Losers
    );
    app.apply(Action::TogglePanelFocus);
    assert_eq!(
        app.industry_detail.as_ref().unwrap().detail_focus,
        IndustryDetailFocus::Constituents
    );
    app.apply(Action::MovePageDown);
    let retained = app.industry_detail.as_ref().unwrap();
    assert_eq!(retained.selected_constituent_code.as_deref(), Some("E"));
    assert_eq!(retained.constituent_scroll_offset, 1);
    app.apply(Action::TogglePanelFocus);
    app.apply(Action::TogglePanelFocus);
    let retained = app.industry_detail.as_ref().unwrap();
    assert_eq!(retained.selected_constituent_code.as_deref(), Some("E"));
    assert_eq!(retained.constituent_scroll_offset, 1);
}

#[test]
fn top_movers_focus_ignores_row_and_page_navigation() {
    let mut app = detail_app(&["A", "B", "C", "D", "E"]);
    for action in [
        Action::MoveUp,
        Action::MoveDown,
        Action::MovePageUp,
        Action::MovePageDown,
    ] {
        app.apply(action);
    }
    let state = app.industry_detail.as_ref().unwrap();
    assert_eq!(state.selected_constituent_code.as_deref(), Some("A"));
    assert_eq!(state.constituent_scroll_offset, 0);
}

#[test]
fn constituents_focus_routes_up_down_and_page_keys_only_locally() {
    let mut app = detail_app(&["A", "B", "C", "D", "E", "F"]);
    let dashboard_focus = app.main_panel_focus;
    let dashboard_industry = app.selected_industry_code.clone();
    app.apply(Action::TogglePanelFocus);
    app.apply(Action::TogglePanelFocus);
    app.apply(Action::MoveDown);
    assert_eq!(
        app.industry_detail
            .as_ref()
            .unwrap()
            .selected_constituent_code
            .as_deref(),
        Some("B")
    );
    app.apply(Action::MovePageDown);
    assert_eq!(
        app.industry_detail
            .as_ref()
            .unwrap()
            .selected_constituent_code
            .as_deref(),
        Some("F")
    );
    app.apply(Action::MovePageUp);
    assert_eq!(
        app.industry_detail
            .as_ref()
            .unwrap()
            .selected_constituent_code
            .as_deref(),
        Some("B")
    );
    assert_eq!(app.main_panel_focus, dashboard_focus);
    assert_eq!(app.selected_industry_code, dashboard_industry);
}

#[test]
fn replacement_preserves_code_then_falls_back_to_old_index_and_empty_clears() {
    let mut state = detail_state(&["A", "B", "C", "D"]);
    state.set_constituent_selection(Some(2), 2);
    state.replace_result(result(&["D", "C", "B", "A"]), 2);
    assert_eq!(state.selected_constituent_code.as_deref(), Some("C"));
    assert_eq!(state.selected_constituent_index, Some(1));

    state.replace_result(result(&["D", "B"]), 2);
    assert_eq!(state.selected_constituent_code.as_deref(), Some("B"));
    assert_eq!(state.selected_constituent_index, Some(1));

    state.set_constituent_selection(Some(1), 2);
    state.replace_result(result(&["D"]), 2);
    assert_eq!(state.selected_constituent_code.as_deref(), Some("D"));
    assert_eq!(state.selected_constituent_index, Some(0));

    state.replace_result(result(&[]), 2);
    assert_eq!(state.selected_constituent_code, None);
    assert_eq!(state.selected_constituent_index, None);
    assert_eq!(state.constituent_scroll_offset, 0);
}

#[test]
fn detail_back_keys_restore_dashboard_and_dashboard_q_still_exits() {
    let mut app = detail_app(&["A", "B"]);
    app.apply(Action::EnterIndustryDetail);
    assert_eq!(app.page, TuiPage::IndustryDetail);
    app.apply(Action::Back);
    assert_eq!(app.page, TuiPage::Dashboard);

    let mut app = detail_app(&["A"]);
    assert!(!app.apply(Action::Quit));
    assert_eq!(app.page, TuiPage::Dashboard);

    let mut dashboard = App::new(TuiIpcClient::new("/tmp/test.sock"));
    assert!(dashboard.apply(Action::Quit));
}

#[test]
fn esc_then_enter_reopens_same_industry_for_twenty_cycles() {
    let mut app = dashboard_industry_app(&["A", "B", "C"], "B");
    for _ in 0..20 {
        apply_key(&mut app, KeyCode::Enter);
        assert_eq!(app.page, TuiPage::IndustryDetail);
        assert_eq!(app.industry_detail_state().unwrap().industry_code, "B");
        apply_key(&mut app, KeyCode::Esc);
        assert_eq!(app.page, TuiPage::Dashboard);
        assert_eq!(app.main_panel_focus(), MainPanelFocus::Industry);
        assert_eq!(app.selected_industry_code.as_deref(), Some("B"));
        assert_eq!(app.industry_selected_index(), Some(1));
        assert!(app.selected_industry_for_detail().is_some());
    }
    apply_key(&mut app, KeyCode::Enter);
    assert_eq!(app.industry_detail_state().unwrap().industry_code, "B");
}

#[test]
fn q_then_enter_reopens_same_industry_for_twenty_cycles() {
    let mut app = dashboard_industry_app(&["A", "B", "C"], "B");
    for _ in 0..20 {
        apply_key(&mut app, KeyCode::Enter);
        assert_eq!(app.page, TuiPage::IndustryDetail);
        assert!(!apply_key(&mut app, KeyCode::Char('q')));
        assert_eq!(app.page, TuiPage::Dashboard);
        assert_eq!(app.main_panel_focus(), MainPanelFocus::Industry);
        assert_eq!(app.selected_industry_code.as_deref(), Some("B"));
    }
    apply_key(&mut app, KeyCode::Enter);
    assert_eq!(app.industry_detail_state().unwrap().industry_code, "B");
}

#[test]
fn restore_resolves_reorder_removal_clamping_empty_and_generation_change() {
    let mut reordered = dashboard_industry_app(&["A", "B", "C"], "B");
    apply_key(&mut reordered, KeyCode::Enter);
    reordered
        .us_industry_monitor
        .record_success(rankings(&["C", "B", "A"]), std::time::Instant::now());
    apply_key(&mut reordered, KeyCode::Esc);
    assert_eq!(reordered.selected_industry_code.as_deref(), Some("B"));
    assert_eq!(reordered.industry_selected_index(), Some(1));
    apply_key(&mut reordered, KeyCode::Enter);
    assert_eq!(
        reordered.industry_detail_state().unwrap().industry_code,
        "B"
    );

    let mut removed = dashboard_industry_app(&["A", "B", "C", "D"], "D");
    apply_key(&mut removed, KeyCode::Enter);
    removed
        .us_industry_monitor
        .record_success(rankings(&["A", "B"]), std::time::Instant::now());
    apply_key(&mut removed, KeyCode::Esc);
    assert_eq!(removed.selected_industry_code.as_deref(), Some("B"));
    assert_eq!(removed.industry_selected_index(), Some(1));

    let mut empty = dashboard_industry_app(&["A", "B"], "B");
    apply_key(&mut empty, KeyCode::Enter);
    empty
        .us_industry_monitor
        .record_success(rankings(&[]), std::time::Instant::now());
    apply_key(&mut empty, KeyCode::Esc);
    assert_eq!(empty.selected_industry_code, None);
    apply_key(&mut empty, KeyCode::Enter);
    assert_eq!(empty.page, TuiPage::Dashboard);
}

#[test]
fn enter_is_no_op_only_when_authoritative_selection_is_absent() {
    let mut app = dashboard_industry_app(&["A", "B"], "missing");
    apply_key(&mut app, KeyCode::Enter);
    assert_eq!(app.page, TuiPage::Dashboard);
    app.selected_industry_code = Some("A".into());
    apply_key(&mut app, KeyCode::Enter);
    assert_eq!(app.industry_detail_state().unwrap().industry_code, "A");
}

#[test]
fn constituent_enter_opens_stock_detail_and_return_restores_selection() {
    let mut app = detail_app(&["A", "B", "C", "D"]);
    app.apply(Action::TogglePanelFocus);
    app.apply(Action::TogglePanelFocus);
    app.apply(Action::MoveDown);
    let before = app.industry_detail.as_ref().unwrap().clone();
    app.apply(Action::EnterIndustryDetail);
    assert_eq!(app.page, TuiPage::StockDetail);
    assert_eq!(app.stock_detail_state().unwrap().security.code, "B");
    app.apply(Action::Back);
    assert_eq!(app.page, TuiPage::IndustryDetail);
    let restored = app.industry_detail.as_ref().unwrap();
    assert_eq!(restored.detail_focus, IndustryDetailFocus::Constituents);
    assert_eq!(
        restored.selected_constituent_code,
        before.selected_constituent_code
    );
    assert_eq!(
        restored.selected_constituent_index,
        before.selected_constituent_index
    );
    assert_eq!(
        restored.constituent_scroll_offset,
        before.constituent_scroll_offset
    );
}

#[test]
fn stock_return_reconciles_removed_and_empty_constituents() {
    let mut removed = detail_app(&["A", "B", "C"]);
    removed.apply(Action::TogglePanelFocus);
    removed.apply(Action::TogglePanelFocus);
    removed.apply(Action::MovePageDown);
    removed.apply(Action::EnterIndustryDetail);
    removed
        .industry_detail
        .as_mut()
        .unwrap()
        .replace_result(result(&["A"]), 4);
    removed.apply(Action::Back);
    assert_eq!(
        removed
            .industry_detail
            .as_ref()
            .unwrap()
            .selected_constituent_code
            .as_deref(),
        Some("A")
    );

    let mut empty = detail_app(&["A"]);
    empty.apply(Action::TogglePanelFocus);
    empty.apply(Action::TogglePanelFocus);
    empty.apply(Action::EnterIndustryDetail);
    empty
        .industry_detail
        .as_mut()
        .unwrap()
        .replace_result(result(&[]), 4);
    empty.apply(Action::Back);
    assert_eq!(
        empty
            .industry_detail
            .as_ref()
            .unwrap()
            .selected_constituent_code,
        None
    );
}

#[test]
fn manual_and_automatic_refresh_keep_loaded_data_and_coalesce_while_in_flight() {
    let mut app = detail_app(&["A", "B"]);
    app.apply(Action::ToggleDetail);
    let state = app.industry_detail.as_ref().unwrap();
    assert!(state.is_refreshing);
    assert!(matches!(
        state.load_state,
        IndustryDetailLoadState::Loaded(_)
    ));
    let generation = state.request_generation;
    app.apply(Action::ToggleDetail);
    app.refresh_industry_detail_if_due();
    assert_eq!(
        app.industry_detail.as_ref().unwrap().request_generation,
        generation
    );
}

#[test]
fn accepted_success_clears_refresh_and_preserves_selection() {
    let mut app = detail_app(&["A", "B", "C"]);
    app.industry_detail
        .as_mut()
        .unwrap()
        .set_constituent_selection(Some(1), 2);
    app.apply(Action::ToggleDetail);
    let generation = app.industry_detail.as_ref().unwrap().request_generation;
    app.detail_tx
        .send(super::app_detail::IndustryDetailEvent::Loaded {
            generation,
            industry_code: "LIST2000".into(),
            result: result(&["C", "B", "A"]),
        })
        .unwrap();
    assert!(app.drain_industry_detail_events());
    let state = app.industry_detail.as_ref().unwrap();
    assert!(!state.is_refreshing);
    assert_eq!(state.selected_constituent_code.as_deref(), Some("B"));
    assert!(state.next_refresh_at.is_some());
}

#[test]
fn refresh_failure_with_last_good_becomes_stale_and_recovery_clears_it() {
    let mut app = detail_app(&["A", "B"]);
    app.apply(Action::ToggleDetail);
    let generation = app.industry_detail.as_ref().unwrap().request_generation;
    app.detail_tx
        .send(super::app_detail::IndustryDetailEvent::Failed {
            generation,
            industry_code: "LIST2000".into(),
            error: "temporary".into(),
        })
        .unwrap();
    app.drain_industry_detail_events();
    let stale = app.industry_detail.as_ref().unwrap();
    let IndustryDetailLoadState::Loaded(stale_result) = &stale.load_state else {
        panic!()
    };
    assert!(stale_result.stale);
    assert_eq!(stale_result.refresh_error.as_deref(), Some("temporary"));

    app.apply(Action::ToggleDetail);
    let generation = app.industry_detail.as_ref().unwrap().request_generation;
    app.detail_tx
        .send(super::app_detail::IndustryDetailEvent::Loaded {
            generation,
            industry_code: "LIST2000".into(),
            result: result(&["A", "B"]),
        })
        .unwrap();
    app.drain_industry_detail_events();
    let IndustryDetailLoadState::Loaded(recovered) =
        &app.industry_detail.as_ref().unwrap().load_state
    else {
        panic!()
    };
    assert!(!recovered.stale);
    assert_eq!(recovered.refresh_error, None);
}

#[test]
fn initial_failure_has_error_and_late_or_closed_events_are_discarded() {
    let mut app = detail_app(&[]);
    app.industry_detail.as_mut().unwrap().load_state = IndustryDetailLoadState::Loading;
    app.apply(Action::ToggleDetail);
    let generation = app.industry_detail.as_ref().unwrap().request_generation;
    app.detail_tx
        .send(super::app_detail::IndustryDetailEvent::Failed {
            generation: generation.saturating_sub(1),
            industry_code: "LIST2000".into(),
            error: "old".into(),
        })
        .unwrap();
    assert!(!app.drain_industry_detail_events());
    assert!(app.industry_detail.as_ref().unwrap().is_refreshing);
    app.restore_dashboard_from_detail();
    app.detail_tx
        .send(super::app_detail::IndustryDetailEvent::Failed {
            generation,
            industry_code: "LIST2000".into(),
            error: "late".into(),
        })
        .unwrap();
    assert!(!app.drain_industry_detail_events());
    assert_eq!(app.page, TuiPage::Dashboard);
}

#[test]
fn reconnect_unsticks_refresh_and_schedules_retry() {
    let mut app = detail_app(&["A"]);
    app.apply(Action::ToggleDetail);
    assert!(app.industry_detail.as_ref().unwrap().is_refreshing);
    app.handle_industry_detail_reconnect();
    let state = app.industry_detail.as_ref().unwrap();
    assert!(!state.is_refreshing);
    assert!(state
        .next_refresh_at
        .is_some_and(|at| at <= std::time::Instant::now()));
}

#[test]
fn mover_defaults_focus_movement_and_action_resolution_are_independent() {
    let mut state = detail_state(&["C1", "C2", "C3"]);
    let mut loaded = result(&["C1", "C2", "C3"]);
    loaded.top_gainers = vec![quote("G1"), quote("G2"), quote("G3")];
    loaded.top_losers = vec![quote("L1"), quote("L2"), quote("L3")];
    state.replace_result(loaded, 3);
    assert_eq!(state.detail_focus, IndustryDetailFocus::Gainers);
    assert_eq!(state.selected_gainer_code.as_deref(), Some("G1"));
    assert_eq!(state.selected_loser_code.as_deref(), Some("L1"));
    assert_eq!(state.selected_constituent_code.as_deref(), Some("C1"));

    state.move_gainer_selection(1);
    assert_eq!(state.selected_gainer_code.as_deref(), Some("G2"));
    assert_eq!(state.selected_loser_code.as_deref(), Some("L1"));
    assert_eq!(state.selected_constituent_code.as_deref(), Some("C1"));
    assert_eq!(
        state.selected_industry_detail_security().unwrap(),
        Security::new(Market::Us, "G2")
    );

    state.detail_focus = IndustryDetailFocus::Losers;
    state.move_loser_selection(2);
    state.move_loser_selection(20);
    assert_eq!(state.selected_loser_code.as_deref(), Some("L3"));
    assert_eq!(state.selected_gainer_code.as_deref(), Some("G2"));
    assert_eq!(
        state.selected_industry_detail_security().unwrap(),
        Security::new(Market::Us, "L3")
    );

    state.detail_focus = IndustryDetailFocus::Constituents;
    state.move_constituent_selection(1, 3);
    assert_eq!(state.selected_constituent_code.as_deref(), Some("C2"));
    assert_eq!(state.selected_gainer_code.as_deref(), Some("G2"));
    assert_eq!(state.selected_loser_code.as_deref(), Some("L3"));
    assert_eq!(
        state.selected_industry_detail_security().unwrap(),
        Security::new(Market::Us, "C2")
    );
}

#[test]
fn mover_empty_navigation_and_tab_cycle_are_safe() {
    let mut app = detail_app(&["C1"]);
    let state = app.industry_detail.as_ref().unwrap();
    assert_eq!(state.selected_gainer_index, None);
    assert_eq!(state.selected_loser_index, None);
    assert_eq!(state.selected_industry_detail_security(), None);
    app.apply(Action::MoveDown);
    assert_eq!(
        app.industry_detail.as_ref().unwrap().selected_gainer_index,
        None
    );
    app.apply(Action::TogglePanelFocus);
    assert_eq!(
        app.industry_detail.as_ref().unwrap().detail_focus,
        IndustryDetailFocus::Losers
    );
    app.apply(Action::MoveDown);
    assert_eq!(
        app.industry_detail.as_ref().unwrap().selected_loser_index,
        None
    );
    app.apply(Action::TogglePanelFocus);
    assert_eq!(
        app.industry_detail.as_ref().unwrap().detail_focus,
        IndustryDetailFocus::Constituents
    );
    app.apply(Action::TogglePanelFocus);
    assert_eq!(
        app.industry_detail.as_ref().unwrap().detail_focus,
        IndustryDetailFocus::Gainers
    );
}

#[test]
fn mover_replacement_preserves_identity_reorder_and_clamps_without_cross_transfer() {
    let mut state = detail_state(&["C1", "C2"]);
    let mut initial = result(&["C1", "C2"]);
    initial.top_gainers = vec![quote("G1"), quote("X"), quote("G3")];
    initial.top_losers = vec![quote("L1"), quote("L2"), quote("Y")];
    state.replace_result(initial, 2);
    state.move_gainer_selection(1);
    state.move_loser_selection(2);

    let mut reordered = result(&["C2", "C1"]);
    reordered.top_gainers = vec![quote("G3"), quote("G1"), quote("X")];
    reordered.top_losers = vec![quote("Y"), quote("L1"), quote("L2")];
    state.replace_result(reordered, 2);
    assert_eq!(state.selected_gainer_code.as_deref(), Some("X"));
    assert_eq!(state.selected_gainer_index, Some(2));
    assert_eq!(state.selected_loser_code.as_deref(), Some("Y"));
    assert_eq!(state.selected_loser_index, Some(0));

    let mut migrated = result(&["C1", "C2"]);
    migrated.top_gainers = vec![quote("G1")];
    migrated.top_losers = vec![quote("X"), quote("L1")];
    state.replace_result(migrated, 2);
    assert_eq!(state.selected_gainer_code.as_deref(), Some("G1"));
    assert_eq!(state.selected_loser_code.as_deref(), Some("X"));
    assert_eq!(state.selected_constituent_code.as_deref(), Some("C1"));

    state.replace_result(result(&["C1"]), 2);
    assert_eq!(state.selected_gainer_index, None);
    assert_eq!(state.selected_loser_index, None);
    assert_eq!(state.selected_constituent_code.as_deref(), Some("C1"));
}

#[test]
fn mover_keys_route_through_real_action_path_and_paging_is_constituent_only() {
    let mut app = detail_app(&["C1", "C2", "C3", "C4", "C5"]);
    let mut loaded = result(&["C1", "C2", "C3", "C4", "C5"]);
    loaded.top_gainers = vec![quote("G1"), quote("G2")];
    loaded.top_losers = vec![quote("L1"), quote("L2")];
    app.industry_detail
        .as_mut()
        .unwrap()
        .replace_result(loaded, 2);

    apply_key(&mut app, KeyCode::Down);
    assert_eq!(
        app.selected_security_for_industry_detail_action()
            .unwrap()
            .code,
        "G2"
    );
    apply_key(&mut app, KeyCode::PageDown);
    assert_eq!(
        app.selected_security_for_industry_detail_action()
            .unwrap()
            .code,
        "G2"
    );
    apply_key(&mut app, KeyCode::Tab);
    apply_key(&mut app, KeyCode::Down);
    assert_eq!(
        app.selected_security_for_industry_detail_action()
            .unwrap()
            .code,
        "L2"
    );
    assert_eq!(
        app.industry_detail
            .as_ref()
            .unwrap()
            .selected_gainer_code
            .as_deref(),
        Some("G2")
    );
    apply_key(&mut app, KeyCode::Tab);
    apply_key(&mut app, KeyCode::PageDown);
    assert_eq!(
        app.industry_detail
            .as_ref()
            .unwrap()
            .selected_constituent_code
            .as_deref(),
        Some("C5")
    );
}
