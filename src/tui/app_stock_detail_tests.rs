use super::*;
use crate::{
    tui::{
        app::app_test_fixtures::load_result,
        input::Action,
        model::{StockDetailLoadState, StockDetailOrigin, StockDetailPageState, TuiPage},
    },
    BasicQuote, GetSnapshotResult, GetSnapshotSource, Market, PeriodRankEntry, PeriodRankResult,
    Security,
};
use std::time::Instant;

fn quote(security: &Security, price: f64) -> BasicQuote {
    BasicQuote {
        security: security.clone(),
        name: Some(format!("Name {}", security.code)),
        is_suspended: false,
        cur_price: price,
        last_close_price: price - 1.0,
        open_price: price - 0.5,
        high_price: price + 1.0,
        low_price: price - 2.0,
        volume: 100,
        turnover: 1000.0,
        turnover_rate: 0.1,
        amplitude: 1.0,
        update_time: Some("2026-07-15 12:00:00".into()),
        update_timestamp: Some(1.0),
    }
}

fn watchlist_app() -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/missing-stock-test.sock"));
    app.apply_load_result(
        Ok(load_result(&["AAPL", "NVDA"], Some("Tech"), true)),
        Some("Tech".into()),
    );
    app.main_panel_focus = MainPanelFocus::Watchlist;
    app
}

fn stock_state(security: Security, generation: u64) -> StockDetailPageState {
    StockDetailPageState {
        display_symbol: crate::api::helpers::format_symbol(&security),
        display_name: security.code.clone(),
        security: security.clone(),
        load_state: StockDetailLoadState::Loading,
        request_generation: generation,
        active_connection_generation: 0,
        origin: StockDetailOrigin::Watchlist {
            group: Some("Tech".into()),
            security,
            index: 0,
            scroll_offset: 0,
        },
    }
}

#[test]
fn watchlist_and_rank_enter_open_immediate_loading_and_invalid_is_noop() {
    let mut watchlist = watchlist_app();
    watchlist.apply(Action::EnterIndustryDetail);
    assert_eq!(watchlist.page, TuiPage::StockDetail);
    let state = watchlist.stock_detail_state().unwrap();
    assert_eq!(state.security, Security::new(Market::Us, "AAPL"));
    assert!(matches!(state.load_state, StockDetailLoadState::Loading));
    assert_eq!(watchlist.current_group(), Some("Tech"));

    let mut rank = App::new(TuiIpcClient::new("/tmp/missing-stock-test.sock"));
    rank.commit_period_rank_success(
        PeriodRankResult {
            all_count: 1,
            entries: vec![PeriodRankEntry {
                rank: 1,
                security: Security::new(Market::Hk, "700"),
                name: "Tencent".into(),
                current_price: 1.0,
                change_ratio: 1.0,
            }],
        },
        Instant::now(),
    );
    rank.main_panel_focus = MainPanelFocus::PeriodRank;
    rank.apply(Action::EnterIndustryDetail);
    assert_eq!(
        rank.stock_detail_state().unwrap().security.market,
        Market::Hk
    );
    rank.commit_period_rank_success(
        PeriodRankResult {
            all_count: 2,
            entries: vec![
                PeriodRankEntry {
                    rank: 1,
                    security: Security::new(Market::Us, "A"),
                    name: "A".into(),
                    current_price: 1.0,
                    change_ratio: 1.0,
                },
                PeriodRankEntry {
                    rank: 2,
                    security: Security::new(Market::Hk, "700"),
                    name: "Tencent".into(),
                    current_price: 1.0,
                    change_ratio: 1.0,
                },
            ],
        },
        Instant::now(),
    );
    rank.apply(Action::Back);
    assert_eq!(rank.page, TuiPage::Dashboard);
    assert_eq!(rank.main_panel_focus(), MainPanelFocus::PeriodRank);
    assert_eq!(
        rank.selected_rank_security(),
        Some(Security::new(Market::Hk, "700"))
    );

    let mut invalid = App::new(TuiIpcClient::new("/tmp/test.sock"));
    invalid.apply(Action::EnterIndustryDetail);
    assert_eq!(invalid.page, TuiPage::Dashboard);
}

#[test]
fn matching_success_and_failure_apply_and_stale_events_are_discarded() {
    let security = Security::new(Market::Us, "AAPL");
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.page = TuiPage::StockDetail;
    app.stock_detail = Some(stock_state(security.clone(), 2));
    app.stock_detail_tx
        .send(super::app_stock_detail::StockDetailEvent::Loaded {
            generation: 1,
            security: security.clone(),
            result: Box::new(GetSnapshotResult {
                security: security.clone(),
                quote: Some(quote(&security, 10.0)),
                source: GetSnapshotSource::Cache,
            }),
        })
        .unwrap();
    assert!(!app.drain_stock_detail_events());
    app.stock_detail_tx
        .send(super::app_stock_detail::StockDetailEvent::Loaded {
            generation: 2,
            security: security.clone(),
            result: Box::new(GetSnapshotResult {
                security: security.clone(),
                quote: Some(quote(&security, 20.0)),
                source: GetSnapshotSource::OpenD,
            }),
        })
        .unwrap();
    assert!(app.drain_stock_detail_events());
    assert!(matches!(
        app.stock_detail_state().unwrap().load_state,
        StockDetailLoadState::Loaded(_)
    ));

    app.stock_detail = Some(stock_state(security.clone(), 3));
    app.stock_detail_tx
        .send(super::app_stock_detail::StockDetailEvent::Failed {
            generation: 3,
            security,
            error: "offline".into(),
        })
        .unwrap();
    assert!(app.drain_stock_detail_events());
    assert!(matches!(
        &app.stock_detail_state().unwrap().load_state,
        StockDetailLoadState::Error(error) if error == "offline"
    ));
}

#[test]
fn security_mismatch_page_close_connection_fence_and_ab_race_keep_b() {
    let a = Security::new(Market::Us, "A");
    let b = Security::new(Market::Us, "B");
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.page = TuiPage::StockDetail;
    app.stock_detail = Some(stock_state(b.clone(), 2));
    for (generation, security, price) in [(2, a.clone(), 1.0), (1, a.clone(), 2.0)] {
        app.stock_detail_tx
            .send(super::app_stock_detail::StockDetailEvent::Loaded {
                generation,
                security: security.clone(),
                result: Box::new(GetSnapshotResult {
                    security,
                    quote: Some(quote(&a, price)),
                    source: GetSnapshotSource::OpenD,
                }),
            })
            .unwrap();
    }
    assert!(!app.drain_stock_detail_events());
    app.stock_detail_tx
        .send(super::app_stock_detail::StockDetailEvent::Loaded {
            generation: 2,
            security: b.clone(),
            result: Box::new(GetSnapshotResult {
                security: b.clone(),
                quote: Some(quote(&b, 30.0)),
                source: GetSnapshotSource::OpenD,
            }),
        })
        .unwrap();
    assert!(app.drain_stock_detail_events());
    assert_eq!(app.stock_detail_state().unwrap().security, b);
    app.stock_detail
        .as_mut()
        .unwrap()
        .active_connection_generation = 2;
    app.daemon_status = Some(crate::tui::app::app_test_fixtures::sample_status(0, 0));
    app.daemon_status.as_mut().unwrap().opend.generation = 3;
    app.stock_detail_tx
        .send(super::app_stock_detail::StockDetailEvent::Failed {
            generation: 2,
            security: Security::new(Market::Us, "B"),
            error: "old connection".into(),
        })
        .unwrap();
    assert!(!app.drain_stock_detail_events());
    app.page = TuiPage::Dashboard;
    app.stock_detail_tx
        .send(super::app_stock_detail::StockDetailEvent::Failed {
            generation: 2,
            security: Security::new(Market::Us, "B"),
            error: "late".into(),
        })
        .unwrap();
    assert!(!app.drain_stock_detail_events());
}

#[test]
fn esc_and_q_restore_watchlist_and_other_stock_keys_are_noops() {
    for back in [Action::Back, Action::Quit] {
        let mut app = watchlist_app();
        app.watchlist_context.move_active_to(1, 2);
        app.apply(Action::EnterIndustryDetail);
        for action in [
            Action::EnterIndustryDetail,
            Action::TogglePanelFocus,
            Action::MoveDown,
            Action::MovePageDown,
            Action::ToggleDetail,
        ] {
            app.apply(action);
            assert_eq!(app.page, TuiPage::StockDetail);
        }
        assert!(!app.apply(back));
        assert_eq!(app.page, TuiPage::Dashboard);
        assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
        assert_eq!(app.selected_security().unwrap().code, "NVDA");
        assert_eq!(app.current_group(), Some("Tech"));
    }
    let mut dashboard = watchlist_app();
    assert!(dashboard.apply(Action::Quit));
}
