//! Executable Phase-061 regression fixtures for lifecycle-coupled TUI transitions.
//!
//! These tests exercise existing App entry/exit and accepted-outcome paths. They
//! deliberately add no production transition abstraction or second state owner.

use std::time::Instant;

use super::{
    app_stock_detail::test_support::{drain_events, send_failed_event},
    app_test_fixtures::{load_result, membership_result, sample_status},
    App, MainPanelFocus,
};
use crate::{
    tui::{
        group_activation::GroupActivationResponse, input::Action, ipc::TuiIpcClient, model::TuiPage,
    },
    Market, PeriodRankEntry, PeriodRankResult, Security,
};

fn app_with_watchlist(symbols: &[&str], group: Option<&str>) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/phase061-missing.sock"));
    app.apply_load_result(
        Ok(load_result(symbols, group, true)),
        group.map(str::to_string),
    );
    app
}

fn rank_result(entries: &[(Market, &str)]) -> PeriodRankResult {
    PeriodRankResult {
        all_count: entries.len() as u32,
        entries: entries
            .iter()
            .enumerate()
            .map(|(index, (market, code))| PeriodRankEntry {
                rank: (index + 1) as u32,
                security: Security::new(market.clone(), *code),
                name: (*code).to_string(),
                current_price: 1.0,
                change_ratio: 1.0,
            })
            .collect(),
    }
}

#[test]
fn transition_fixture_watchlist_restores_security_group_and_clamped_scroll_after_reorder() {
    let mut app = app_with_watchlist(&["A", "B", "C"], Some("Tech"));
    app.watchlist_context.move_active_to(1, 3);
    app.detail_scroll.offset = 99;
    app.apply(Action::Enter);
    let detail = app.stock_detail_state().cloned().expect("detail opens");
    assert_eq!(detail.security, Security::new(Market::Us, "B"));
    assert!(matches!(
        detail.origin,
        crate::tui::model::StockDetailOrigin::Watchlist { .. }
    ));

    // Current row order changes while detail is open. Restoration must prefer B
    // by full Security rather than the saved index.
    app.apply_load_result(
        Ok(load_result(&["C", "A", "B"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    // apply_load_result does not change the page, so restore the fixture's
    // intended detail page/state after changing the backing dashboard model.
    app.page = TuiPage::StockDetail;
    app.stock_detail = Some(detail);
    app.apply(Action::Back);

    assert_eq!(app.page, TuiPage::Dashboard);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
    assert_eq!(app.current_group(), Some("Tech"));
    assert_eq!(app.selected(), 2, "B follows canonical Security identity");
    assert!(app.detail_scroll().offset <= app.detail_total_rows().unwrap_or(0));
}

#[test]
fn transition_fixture_watchlist_falls_back_to_saved_index_when_security_disappears() {
    let mut app = app_with_watchlist(&["A", "B", "C"], Some("Tech"));
    app.watchlist_context.move_active_to(2, 3);
    app.apply(Action::Enter);
    let detail = app.stock_detail_state().cloned().expect("detail opens");

    app.apply_load_result(
        Ok(load_result(&["A", "B"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    app.page = TuiPage::StockDetail;
    app.stock_detail = Some(detail);
    app.apply(Action::Quit);

    assert_eq!(app.page, TuiPage::Dashboard);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
    assert_eq!(app.selected(), 1, "saved index clamps when C vanished");
}

#[test]
fn transition_fixture_rank_and_etf_origins_restore_identity_before_index_fallback() {
    let mut rank_app = app_with_watchlist(&["A"], None);
    rank_app.commit_period_rank_success(
        rank_result(&[(Market::Us, "R1"), (Market::Hk, "R2")]),
        Instant::now(),
    );
    rank_app.main_panel_focus = MainPanelFocus::PeriodRank;
    rank_app.move_rank_selection_next();
    rank_app.apply(Action::Enter);
    let rank_detail = rank_app.stock_detail_state().cloned().expect("rank detail");
    rank_app.commit_period_rank_success(
        rank_result(&[(Market::Hk, "R2"), (Market::Us, "R1")]),
        Instant::now(),
    );
    rank_app.page = TuiPage::StockDetail;
    rank_app.stock_detail = Some(rank_detail);
    rank_app.apply(Action::Back);
    assert_eq!(rank_app.main_panel_focus(), MainPanelFocus::PeriodRank);
    assert_eq!(
        rank_app.selected_rank_security(),
        Some(Security::new(Market::Hk, "R2"))
    );
    assert_eq!(rank_app.period_rank_selected(), Some(0));

    let mut etf_app = app_with_watchlist(&["A"], None);
    etf_app.etf_market.members = vec![Security::new(Market::Us, "QQQ")];
    etf_app.etf_market.quotes.insert(
        Security::new(Market::Us, "QQQ"),
        crate::tui::etf_market::EtfQuoteView {
            last_price: Some("1".into()),
            change_rate: Some("1".into()),
            change_rate_f64: Some(1.0),
            name: Some("QQQ".into()),
        },
    );
    etf_app.main_panel_focus = MainPanelFocus::EtfBenchmark;
    etf_app.apply(Action::Enter);
    let etf_detail = etf_app.stock_detail_state().cloned().expect("ETF detail");
    etf_app.page = TuiPage::StockDetail;
    etf_app.stock_detail = Some(etf_detail);
    etf_app.apply(Action::Back);
    assert_eq!(etf_app.main_panel_focus(), MainPanelFocus::EtfBenchmark);
    assert_eq!(etf_app.selected_etf_index(), Some(0));
}

#[test]
fn transition_fixture_exit_before_worker_and_superseded_or_connection_mismatched_events_are_ignored(
) {
    let mut app = app_with_watchlist(&["A", "B"], None);
    app.apply(Action::Enter);
    let first = app.stock_detail_state().cloned().expect("first detail");
    app.apply(Action::Back);
    send_failed_event(
        &app,
        first.request_generation,
        first.security.clone(),
        "late first",
    );
    assert!(!drain_events(&mut app));
    assert_eq!(app.page, TuiPage::Dashboard);
    assert!(app.stock_detail_state().is_none());

    let mut entry_status = sample_status(0, 0);
    entry_status.opend.generation = 1;
    app.daemon_status = Some(entry_status);
    app.apply(Action::Enter);
    let current = app.stock_detail_state().cloned().expect("second detail");

    let mut status = sample_status(0, 0);
    status.opend.generation = current
        .active_connection_generation
        .saturating_add(1)
        .max(1);
    app.daemon_status = Some(status);
    send_failed_event(&app, first.request_generation, first.security, "superseded");
    assert!(!drain_events(&mut app));
    assert!(matches!(
        app.stock_detail_state().unwrap().load_state,
        crate::tui::model::StockDetailLoadState::Loading
    ));
    send_failed_event(
        &app,
        current.request_generation,
        current.security,
        "connection changed",
    );
    assert!(!drain_events(&mut app));
    assert!(matches!(
        app.stock_detail_state().unwrap().load_state,
        crate::tui::model::StockDetailLoadState::Loading
    ));
}

#[test]
fn transition_fixture_group_activation_supersession_reuse_and_stale_predicate() {
    let mut app = app_with_watchlist(&["A"], None);
    app.visible_group_index = 1; // Tech
    app.activate_visible_group();
    let tech = app.group_activation_pending.clone().expect("Tech pending");
    app.activate_visible_group();
    assert_eq!(
        app.group_activation_pending.as_ref().unwrap().generation,
        tech.generation
    );

    app.visible_group_index = 2; // AI
    app.activate_visible_group();
    let ai = app.group_activation_pending.clone().expect("AI pending");
    assert!(ai.generation > tech.generation);
    assert!(!app.group_activation_response_is_current(tech.generation, tech.group_name.as_deref()));

    app.visible_group_index = 1;
    app.activate_visible_group();
    let reused = app
        .group_activation_pending
        .clone()
        .expect("reused Tech pending");
    assert_eq!(reused.generation, tech.generation);
    assert!(app.group_activation_response_is_current(tech.generation, tech.group_name.as_deref()));
    assert!(!app.group_activation_response_is_current(ai.generation, ai.group_name.as_deref()));

    // Script a stale remote error through the existing worker channel. It must
    // not apply an activation error or replace the current Tech pending state.
    app.group_activation_worker
        .inject_response(GroupActivationResponse {
            generation: ai.generation,
            group_name: ai.group_name,
            result: Err("stale remote error".into()),
        });
    let _ = app.drain_group_activation();
    assert_eq!(
        app.group_activation_pending
            .as_ref()
            .map(|pending| pending.generation),
        Some(tech.generation)
    );
    assert!(app.group_activation_error().is_none());
}

#[test]
fn transition_fixture_cross_panel_precedence_preserves_detail_scroll_and_group_tabs() {
    let mut app = app_with_watchlist(&["A", "B"], None);
    app.apply(Action::FocusWatchlistPanel);
    assert!(app.visible_groups_focused());
    let selected = app.selected();
    app.apply(Action::MoveRight);
    assert_eq!(app.visible_group_index(), 1);
    assert_eq!(app.selected(), selected);

    app.apply(Action::FocusWatchlistPanel);
    assert!(app.visible_symbols_focused());
    app.apply(Action::ToggleDetail);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::DetailPanel);
    let selected = app.selected();
    app.apply(Action::MoveDown);
    assert_eq!(
        app.selected(),
        selected + 1,
        "the existing detail-scroll handler mutates scroll state but returns false, so dashboard selection routing continues"
    );

    app.apply(Action::TogglePanelFocus);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
    app.apply(Action::FocusRankPanel);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::PeriodRank);

    // Existing membership result fixture keeps the App-owned membership path
    // available to future transition scripts without a new runtime seam.
    app.apply_membership_result(
        Ok(membership_result(&["A"], Some("Tech"))),
        Some("Tech".into()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
}
