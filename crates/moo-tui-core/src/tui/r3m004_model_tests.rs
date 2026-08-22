//! R3M-004 — TUI model consumption of `SymbolView.rolling_3m_pct`.
//!
//! Model/data propagation only: watchlist rows and the ETF quote view carry
//! the value; change detection uses existing whole-view comparison; ranking,
//! ordering, rendering, and formatting are untouched.

use crate::tui::app::app_live::test_support::apply_live_update_for_test;
use crate::tui::app::App;
use crate::tui::ipc::{TuiIpcClient, TuiLiveUpdate};
use moo::{IpcEvent, Market, Security, SymbolDisplay};

fn sec(code: &str) -> Security {
    Security::new(Market::Us, code)
}

fn symbol_view(code: &str, rolling_3m_pct: Option<f64>) -> moo::SymbolView {
    moo::SymbolView {
        symbol: sec(code),
        display: SymbolDisplay {
            market: "US".into(),
            code: code.into(),
            name: None,
            label: format!("US.{code}"),
        },
        quote: None,
        feed_status: moo::SymbolFeedStatus {
            basic_quote: moo::FeedDataStatus::Live,
            order_book: moo::FeedDataStatus::NotRequested,
            ticker: moo::FeedDataStatus::NotRequested,
            timeline: moo::FeedDataStatus::NotRequested,
            kline: Vec::new(),
        },
        freshness: None,
        warnings: Vec::new(),
        rolling_3m_pct,
    }
}

fn app_with_group_row(code: &str) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3m004-test.sock"));
    app.active_custom_group_members.insert(sec(code));
    let mut members = std::collections::HashSet::new();
    members.insert(sec(code));
    let details = vec![crate::tui::model::SelectedSymbolDetail {
        security: sec(code),
        symbol: code.to_string(),
        name: code.to_string(),
        snapshot: "-".into(),
        snapshot_source: "pending".into(),
        last: "--".into(),
        change: "--".into(),
        change_rate: "--".into(),
        open: "--".into(),
        high: "--".into(),
        low: "--".into(),
        prev_close: "--".into(),
        volume: "--".into(),
        turnover: "--".into(),
        turnover_rate: "--".into(),
        amplitude: "--".into(),
        updated_at: "pending".into(),
        candles: Vec::new(),
        errors: vec!["pending live BasicQuote".into()],
    }];
    let rows = vec![crate::tui::model::WatchlistTableRow {
        security: sec(code),
        symbol: code.to_string(),
        last: "--".into(),
        change: "--".into(),
        change_rate: "--".into(),
        snapshot_source: "pending".into(),
        min3: "-".into(),
        min15: "-".into(),
        min60: "-".into(),
        errors: "waiting".into(),
        live_state: crate::tui::model::LiveRowState::Pending,
        rolling_3m_pct: None,
    }];
    app.state = crate::tui::app::ScreenState::Loaded {
        model: crate::tui::model::LoadedViewModel {
            membership_generation: Some(1),
            rows,
            details,
            status: crate::tui::model::StatusSummary {
                connection: String::new(),
                subscription_count: String::new(),
                subscriber_count: String::new(),
                startup_feed: String::new(),
                last_refresh: String::new(),
            },
            data_state: crate::tui::model::DataState::Ok,
            empty_message: None,
        },
        last_error: None,
    };
    app
}

fn row_of(app: &App) -> &crate::tui::model::WatchlistTableRow {
    match &app.state {
        crate::tui::app::ScreenState::Loaded { model, .. } => &model.rows[0],
        other => panic!("expected loaded state, got {other:?}"),
    }
}

// ── Watchlist propagation (§1–3) ──

#[test]
fn r3m004_positive_value_reaches_watchlist_row() {
    let mut app = app_with_group_row("SPY");
    let applied = apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", Some(1.25)))),
    );
    assert!(applied, "rolling-only change must be detected");
    assert_eq!(row_of(&app).rolling_3m_pct, Some(1.25));
}

#[test]
fn r3m004_negative_value_reaches_watchlist_row_unchanged() {
    let mut app = app_with_group_row("SPY");
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", Some(-0.75)))),
    );
    assert_eq!(row_of(&app).rolling_3m_pct, Some(-0.75));
}

#[test]
fn r3m004_none_stays_none_and_is_not_synthesized_to_zero() {
    let mut app = app_with_group_row("SPY");
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", None))),
    );
    assert_eq!(row_of(&app).rolling_3m_pct, None);
}

// ── Change detection (§4/§5) ──

#[test]
fn r3m004_rolling_only_change_is_detected() {
    let mut app = app_with_group_row("SPY");
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", Some(0.10)))),
    );
    // Rolling-only change: same (quote-less) view shape, new pct.
    assert!(apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", Some(0.20))))
    ));
    assert_eq!(row_of(&app).rolling_3m_pct, Some(0.20));
}

#[test]
fn r3m004_unchanged_rolling_value_is_no_op() {
    let mut app = app_with_group_row("SPY");
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", Some(0.10)))),
    );
    assert!(!apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", Some(0.10))))
    ));
    assert_eq!(row_of(&app).rolling_3m_pct, Some(0.10));
}

// ── ETF propagation + rank preservation (§7–11) ──

fn etf_app_with_member(code: &str) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3m004-test.sock"));
    app.etf_market.members = vec![sec(code)];
    app
}

#[test]
fn r3m004_positive_value_reaches_etf_quote_view() {
    let mut app = etf_app_with_member("QQQ");
    let changed = app
        .etf_market
        .apply_cached_quote(&symbol_view("QQQ", Some(0.65)));
    assert!(changed);
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("QQQ"))
            .unwrap()
            .rolling_3m_pct,
        Some(0.65)
    );
}

#[test]
fn r3m004_negative_value_reaches_etf_quote_view_unchanged() {
    let mut app = etf_app_with_member("QQQ");
    app.etf_market
        .apply_cached_quote(&symbol_view("QQQ", Some(-1.5)));
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("QQQ"))
            .unwrap()
            .rolling_3m_pct,
        Some(-1.5)
    );
}

#[test]
fn r3m004_etf_none_stays_none() {
    let mut app = etf_app_with_member("QQQ");
    app.etf_market.apply_cached_quote(&symbol_view("QQQ", None));
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("QQQ"))
            .unwrap()
            .rolling_3m_pct,
        None
    );
}

#[test]
fn r3m004_rolling_only_etf_change_is_detected() {
    let mut app = etf_app_with_member("QQQ");
    app.etf_market
        .apply_cached_quote(&symbol_view("QQQ", Some(0.10)));
    assert!(app
        .etf_market
        .apply_cached_quote(&symbol_view("QQQ", Some(0.20))));
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("QQQ"))
            .unwrap()
            .rolling_3m_pct,
        Some(0.20)
    );
}

#[test]
fn r3m004_rolling_only_etf_change_preserves_rank_order() {
    let mut app = etf_app_with_member("QQQ");
    // Seed two members with distinct change rates to establish an order.
    app.etf_market.members = vec![sec("QQQ"), sec("IGV")];
    app.etf_market
        .apply_cached_quote(&symbol_view("QQQ", Some(0.10)));
    let mut igv_view = symbol_view("IGV", None);
    igv_view.quote = Some(moo::QuoteView {
        last_price: Some("100.000000".into()),
        change_rate: Some("2.00%".into()),
        open_price: None,
        high_price: None,
        low_price: None,
        prev_close_price: None,
        volume: None,
        turnover: None,
        change: None,
        update_time: None,
    });
    app.etf_market.apply_cached_quote(&igv_view);
    let order_before: Vec<String> = app
        .etf_market
        .unified()
        .iter()
        .map(|row| row.symbol.clone())
        .collect();

    // Rolling-only change for QQQ must not reorder anything.
    assert!(app
        .etf_market
        .apply_cached_quote(&symbol_view("QQQ", Some(0.20))));
    let order_after: Vec<String> = app
        .etf_market
        .unified()
        .iter()
        .map(|row| row.symbol.clone())
        .collect();
    assert_eq!(order_before, order_after, "rank/order unchanged");
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("QQQ"))
            .unwrap()
            .rolling_3m_pct,
        Some(0.20)
    );
}

// ── Full ingestion path through apply_live_update (§12) ──

#[test]
fn r3m004_live_ingestion_reaches_watchlist_row_and_etf_model() {
    let mut app = etf_app_with_member("SPY");
    app.active_custom_group_members.insert(sec("SPY"));
    let details = vec![crate::tui::model::SelectedSymbolDetail {
        security: sec("SPY"),
        symbol: "SPY".to_string(),
        name: "SPY".to_string(),
        snapshot: "-".into(),
        snapshot_source: "pending".into(),
        last: "--".into(),
        change: "--".into(),
        change_rate: "--".into(),
        open: "--".into(),
        high: "--".into(),
        low: "--".into(),
        prev_close: "--".into(),
        volume: "--".into(),
        turnover: "--".into(),
        turnover_rate: "--".into(),
        amplitude: "--".into(),
        updated_at: "pending".into(),
        candles: Vec::new(),
        errors: vec!["pending live BasicQuote".into()],
    }];
    let rows = vec![crate::tui::model::WatchlistTableRow {
        security: sec("SPY"),
        symbol: "SPY".to_string(),
        last: "--".into(),
        change: "--".into(),
        change_rate: "--".into(),
        snapshot_source: "pending".into(),
        min3: "-".into(),
        min15: "-".into(),
        min60: "-".into(),
        errors: "waiting".into(),
        live_state: crate::tui::model::LiveRowState::Pending,
        rolling_3m_pct: None,
    }];
    app.state = crate::tui::app::ScreenState::Loaded {
        model: crate::tui::model::LoadedViewModel {
            membership_generation: Some(1),
            rows,
            details,
            status: crate::tui::model::StatusSummary {
                connection: String::new(),
                subscription_count: String::new(),
                subscriber_count: String::new(),
                startup_feed: String::new(),
                last_refresh: String::new(),
            },
            data_state: crate::tui::model::DataState::Ok,
            empty_message: None,
        },
        last_error: None,
    };

    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", Some(2.5)))),
    );

    assert_eq!(row_of(&app).rolling_3m_pct, Some(2.5), "watchlist row");
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("SPY"))
            .unwrap()
            .rolling_3m_pct,
        Some(2.5),
        "ETF model"
    );
}
