use super::{
    app_live::test_support::apply_live_update_for_test, app_test_fixtures::load_result, App,
};
use crate::{
    tui::{
        input::Action,
        ipc::{
            build_ensure_basic_quote_request, build_subscribe_events_request, TuiIpcClient,
            TuiLiveUpdate,
        },
    },
    FeedDataStatus, IpcEvent, Market, MarketDataFeed, QuoteView, Security, SymbolDisplay,
    SymbolFeedStatus, SymbolView,
};

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn symbol_view(price: &str, update_time: &str) -> SymbolView {
    SymbolView {
        symbol: us_aapl(),
        display: SymbolDisplay {
            market: "US".to_string(),
            code: "AAPL".to_string(),
            name: Some("AAPL".to_string()),
            label: "US.AAPL".to_string(),
        },
        quote: Some(QuoteView {
            last_price: Some(price.to_string()),
            open_price: Some("100.000000".to_string()),
            high_price: Some("103.000000".to_string()),
            low_price: Some("99.000000".to_string()),
            prev_close_price: Some("100.000000".to_string()),
            volume: Some(12345),
            turnover: Some("1234500.000000".to_string()),
            change: Some("2.000000".to_string()),
            change_rate: Some("2.000000".to_string()),
            update_time: Some(update_time.to_string()),
        }),
        feed_status: SymbolFeedStatus {
            basic_quote: FeedDataStatus::Live,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: Vec::new(),
        },
        freshness: None,
        warnings: Vec::new(),
    }
}

#[test]
fn tui_subscribes_to_visible_watchlist_symbols() {
    match build_subscribe_events_request() {
        crate::IpcRequest::SubscribeEvents { .. } => {}
        other => panic!("unexpected request: {other:?}"),
    }
    match build_ensure_basic_quote_request(us_aapl(), 0) {
        crate::IpcRequest::EnsureSymbolFeeds { symbol, feeds, .. } => {
            assert_eq!(symbol, us_aapl());
            assert_eq!(feeds, vec![MarketDataFeed::BasicQuote]);
        }
        other => panic!("unexpected request: {other:?}"),
    }
}

#[test]
fn tui_applies_repeated_quote_updates_to_existing_row() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    let first = TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t1")));
    let second = TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("102.000000", "t2")));

    assert!(apply_live_update_for_test(&mut app, first));
    assert_eq!(app.current_model().unwrap().rows[0].last, "101.00");
    assert!(apply_live_update_for_test(&mut app, second));
    let model = app.current_model().unwrap();
    assert_eq!(model.rows[0].last, "102.00");
    assert_eq!(model.details[0].updated_at, "t2");
}

#[test]
fn tui_redraw_path_observes_updated_row_values() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("104.000000", "t4"))),
    );
    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| crate::tui::render::draw(frame, &app))
        .expect("draw");
    let rendered = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(rendered.contains("104.00"), "rendered={rendered}");
}

#[test]
fn selection_or_focus_change_does_not_stop_global_quote_updates() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    app.apply(Action::ToggleWatchlistFocus);
    assert!(apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("105.000000", "t5")))
    ));
    assert_eq!(app.current_model().unwrap().rows[0].last, "105.00");
}

#[test]
fn secondary_feed_timer_does_not_block_main_ipc_event_processing() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    let timeout = app.main_poll_timeout_at(std::time::Instant::now());
    assert!(timeout <= std::time::Duration::from_millis(100));
}
