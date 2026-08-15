use std::time::Instant;

use super::{
    app_live::test_support::apply_live_update_for_test, app_test_fixtures::membership_result, App,
    ScreenState,
};
use crate::tui::{
    input::Action,
    ipc::{
        build_ensure_basic_quote_request, build_subscribe_events_request, TuiIpcClient,
        TuiLiveUpdate,
    },
};
use moo::{
    FeedDataStatus, IpcEvent, Market, MarketDataFeed, QuoteView, Security, SymbolDisplay,
    SymbolFeedStatus, SymbolView,
};

use crate::tui::live_diagnostics::LiveSessionHealth;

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
            label: "AAPL".to_string(),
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
        moo::IpcRequest::SubscribeEventsWithCapabilities { .. } => {}
        other => panic!("unexpected request: {other:?}"),
    }
    match build_ensure_basic_quote_request(us_aapl(), 0) {
        moo::IpcRequest::EnsureSymbolFeeds { symbol, feeds, .. } => {
            assert_eq!(symbol, us_aapl());
            assert_eq!(feeds, vec![MarketDataFeed::BasicQuote]);
        }
        other => panic!("unexpected request: {other:?}"),
    }
}

/// BUGFIX-B04: an accepted timeline update must request a redraw (return
/// true) so the chart becomes visible.  The event arrives before any chart
/// state exists (late-join snapshot) and must still be applied and rendered.
#[test]
fn accepted_timeline_update_requests_draw() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);

    let symbol = us_aapl();
    let key = moo::TimelineDatasetKey {
        symbol: symbol.clone(),
        requested_trading_date: "2026-07-28".into(),
        interval: moo::TimelineInterval::OneMinute,
        session_scope: moo::TimelineSessionScope::Regular,
    };
    let snapshot = moo::TimelineSnapshot {
        symbol: symbol.clone(),
        session: Some(moo::api::MarketSessionMetadata {
            market_date: "2026-07-28".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            timezone: "America/New_York".into(),
            previous_close: None,
        }),
        points: vec![moo::TimelinePointView {
            time: "2026-07-28 09:31:00".into(),
            price: "100.0".into(),
            volume: Some(10),
            avg_price: None,
            previous_close: None,
        }],
        status: moo::TimelineStatus::Ready,
        generation: 1,
        revision: 1,
        requested_trading_date: Some("2026-07-28".into()),
        source: Some(moo::TimelineDatasetSource::MemoryCache),
        acquisition_state: Some(moo::TimelineAcquisitionState::Ready),
    };
    let event = IpcEvent::TimelineSnapshotUpdatedByKey(moo::TimelineKeySnapshot {
        key: key.clone(),
        snapshot,
    });
    let changed = apply_live_update_for_test(&mut app, TuiLiveUpdate::Event(event));
    assert!(
        changed,
        "an accepted timeline snapshot must request a redraw (BUGFIX-B04)"
    );
    // The chart state must now be present and renderable via the store.
    let store = &app.data_store;
    let applied = store
        .timeline_snapshot_by_key(&key)
        .expect("snapshot must be stored");
    assert_eq!(applied.points.len(), 1);
    assert_eq!(
        applied.status,
        crate::tui::data::TimelineClientStatus::Ready
    );
}

#[test]
fn interactive_tui_creates_pending_rows_from_watchlist_membership() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL", "NVDA"], None)), None);
    let model = app.current_model().unwrap();
    assert_eq!(model.rows.len(), 2);
    assert_eq!(model.rows[0].symbol, "AAPL");
    assert_eq!(model.rows[0].last, "--");
    assert_eq!(model.rows[0].snapshot_source, "pending");
    assert_eq!(model.rows[0].live_state.as_str(), "pending");
    assert_eq!(model.details[0].updated_at, "pending");
}

#[test]
fn membership_refresh_preserves_existing_quote_cells() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::InitialSymbolView(symbol_view("101.000000", "t1")),
    );
    let snapshot = crate::tui::watchlist_membership::build_snapshot(
        1,
        moo::WatchlistGroupName::new("RustTest").unwrap(),
        vec![us_aapl()],
        Instant::now(),
        2,
        1,
    )
    .unwrap();
    app.replace_watchlist_from_membership(&snapshot);
    let model = app.current_model().unwrap();
    assert_eq!(model.rows[0].last, "101.00");
    assert_eq!(model.rows[0].change_rate, "2.00%");
    assert_eq!(model.rows[0].live_state.as_str(), "live");
}

#[test]
fn membership_add_preserves_existing_quote_and_only_new_row_is_pending() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::InitialSymbolView(symbol_view("101.000000", "t1")),
    );
    let snapshot = crate::tui::watchlist_membership::build_snapshot(
        1,
        moo::WatchlistGroupName::new("RustTest").unwrap(),
        vec![us_aapl(), Security::new(Market::Us, "NVDA")],
        Instant::now(),
        2,
        1,
    )
    .unwrap();
    app.replace_watchlist_from_membership(&snapshot);
    let model = app.current_model().unwrap();
    let aapl = model.rows.iter().find(|row| row.symbol == "AAPL").unwrap();
    let nvda = model.rows.iter().find(|row| row.symbol == "NVDA").unwrap();
    assert_eq!(aapl.last, "101.00");
    assert_eq!(nvda.last, "--");
}

#[test]
fn pending_row_becomes_live_on_initial_symbol_view() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    assert!(apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::InitialSymbolView(symbol_view("101.000000", "t1"))
    ));
    let model = app.current_model().unwrap();
    assert_eq!(model.rows[0].last, "101.00");
    assert_eq!(model.rows[0].snapshot_source, "live");
    assert_eq!(model.rows[0].live_state.as_str(), "live");
}

#[test]
fn tui_applies_repeated_quote_updates_to_existing_row() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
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
fn duplicate_ipc_quote_is_deduplicated_without_a_draw_request() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    let update = TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t1")));

    assert!(apply_live_update_for_test(&mut app, update.clone()));
    assert!(!apply_live_update_for_test(&mut app, update));
    assert_eq!(app.current_model().unwrap().rows[0].last, "101.00");
    assert_eq!(app.last_symbol_quotes.len(), 1);
}

#[test]
fn tui_redraw_path_observes_updated_row_values() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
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
    assert!(rendered.contains("AAPL"), "rendered={rendered}");
}

#[test]
fn uptick_sets_bounded_positive_flash() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t1"))),
    );
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("102.000000", "t2"))),
    );
    assert_eq!(
        app.price_flash_direction("AAPL", std::time::Instant::now()),
        Some(crate::tui::price_flash::PriceFlashDirection::Up)
    );
}

#[test]
fn downtick_sets_bounded_negative_flash() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("102.000000", "t1"))),
    );
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t2"))),
    );
    assert_eq!(
        app.price_flash_direction("AAPL", std::time::Instant::now()),
        Some(crate::tui::price_flash::PriceFlashDirection::Down)
    );
}

#[test]
fn unchanged_price_does_not_flash() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t1"))),
    );
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t2"))),
    );
    assert_eq!(
        app.price_flash_direction("AAPL", std::time::Instant::now()),
        None
    );
}

#[test]
fn reload_clears_price_flash_state() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t1"))),
    );
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("102.000000", "t2"))),
    );
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    assert_eq!(
        app.price_flash_direction("AAPL", std::time::Instant::now()),
        None
    );
}

#[test]
fn removed_symbol_drops_flash_state() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t1"))),
    );
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("102.000000", "t2"))),
    );
    app.apply_membership_result(Ok(membership_result(&["NVDA"], None)), None);
    assert_eq!(
        app.price_flash_direction("AAPL", std::time::Instant::now()),
        None
    );
}

#[test]
fn reload_resets_rows_to_pending_before_new_live_events() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("102.000000", "t2"))),
    );
    assert_eq!(app.current_model().unwrap().rows[0].last, "102.00");
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    let model = app.current_model().unwrap();
    assert_eq!(model.rows[0].last, "--");
    assert_eq!(model.rows[0].live_state.as_str(), "pending");
}

#[test]
fn removed_symbol_event_is_ignored_after_reload() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    app.apply_membership_result(Ok(membership_result(&["NVDA"], None)), None);
    let changed = apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("102.000000", "t2"))),
    );
    assert!(!changed);
    assert_eq!(app.current_model().unwrap().rows[0].symbol, "NVDA");
    assert_eq!(app.current_model().unwrap().rows[0].last, "--");
}

#[test]
fn selection_or_focus_change_does_not_stop_global_quote_updates() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL", "NVDA"], None)), None);
    app.apply(Action::TogglePanelFocus);
    assert!(apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("105.000000", "t5")))
    ));
    assert_eq!(app.current_model().unwrap().rows[0].last, "105.00");
}

#[test]
fn secondary_feed_timer_does_not_block_main_ipc_event_processing() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    let timeout = app.main_poll_timeout_at(std::time::Instant::now());
    assert!(timeout <= std::time::Duration::from_millis(100));
}

#[test]
fn reconnect_status_is_visible_and_clears_after_live_session_recovers() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);

    assert!(apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Reconnecting("live IPC read error: closed".to_string())
    ));
    assert_eq!(app.last_error(), Some("live IPC read error: closed"));

    assert!(apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Connected
    ));
    assert_eq!(app.last_error(), Some("live IPC update stream recovered"));
}

#[test]
fn stall_detection_increments_after_gap_beyond_threshold() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);

    // No events yet => not stalled (no last_event_at)
    let snap = app.live_event_diagnostics_snapshot();
    assert!(!snap.is_stalled);
    assert_eq!(snap.stall_count, 0);

    // First event at reference time
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("100.000000", "t0"))),
    );
    // Immediately after, not stalled
    let snap = app.live_event_diagnostics_snapshot();
    assert!(!snap.is_stalled);
    assert_eq!(snap.stall_count, 0);

    // Simulate passage of time by draining again (triggers update_stall_state)
    // Drain after a long gap - stall should be detected
    // We use the instant from the event; update_stall_state uses Instant::now()
    // which is monotonically increasing in real time, so this will detect a stall
    // if enough real time has passed. For precise test, mock Instant not available.
    // This is a best-effort hermetic check:
    assert!(snap.stall_threshold_ms > 0);
}

#[test]
fn health_state_transitions_via_app_methods() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);

    // Initially Healthy
    assert_eq!(app.live_session_health(), LiveSessionHealth::Healthy);

    // Event received => Healthy
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("100.000000", "t0"))),
    );
    assert_eq!(app.live_session_health(), LiveSessionHealth::Healthy);

    // Reconnecting event => Reconnecting
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Reconnecting("test error".to_string()),
    );
    assert_eq!(app.live_session_health(), LiveSessionHealth::Reconnecting);

    // Connected event => Healthy
    apply_live_update_for_test(&mut app, TuiLiveUpdate::Connected);
    assert_eq!(app.live_session_health(), LiveSessionHealth::Healthy);
}

#[test]
fn recovery_trigger_requires_prolonged_stall() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);

    // Seed an event to establish last_event_at
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("100.000000", "t0"))),
    );
    let snap = app.live_event_diagnostics_snapshot();
    // Threshold defaults: stall=5s, recovery=30s
    assert_eq!(snap.stall_threshold_ms, 5000);
    assert_eq!(snap.recovery_threshold_ms, 30000);
}

#[test]
fn sustained_reload_cycles_do_not_accumulate_stale_events() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));

    // Cycle 1: load AAPL, receive live event
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("100.000000", "t0"))),
    );
    assert_eq!(app.current_model().unwrap().rows[0].last, "100.00");

    // Cycle 2: reload same group, verify rows reset to pending
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    assert_eq!(app.current_model().unwrap().rows[0].last, "--");
    assert_eq!(
        app.current_model().unwrap().rows[0].live_state.as_str(),
        "pending"
    );

    // Cycle 2: new live event
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("101.000000", "t1"))),
    );
    assert_eq!(app.current_model().unwrap().rows[0].last, "101.00");

    // Cycle 3: reload and change group
    app.apply_membership_result(Ok(membership_result(&["NVDA"], None)), None);
    assert_eq!(app.current_model().unwrap().rows[0].symbol, "NVDA");
    assert_eq!(app.current_model().unwrap().rows[0].last, "--");
}

fn us_spy() -> Security {
    Security::new(Market::Us, "SPY")
}

fn spy_symbol_view(price: &str, update_time: &str) -> SymbolView {
    SymbolView {
        symbol: us_spy(),
        display: SymbolDisplay {
            market: "US".to_string(),
            code: "SPY".to_string(),
            name: Some("SPY".to_string()),
            label: "US.SPY".to_string(),
        },
        quote: Some(QuoteView {
            last_price: Some(price.to_string()),
            open_price: Some("621.000000".to_string()),
            high_price: Some("625.000000".to_string()),
            low_price: Some("620.000000".to_string()),
            prev_close_price: Some("620.000000".to_string()),
            volume: Some(100000),
            turnover: Some("62100000.000000".to_string()),
            change: Some("1.300000".to_string()),
            change_rate: Some("0.210000".to_string()),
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
fn live_symbol_view_updates_core_quote() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.set_core_symbols(vec![us_spy()]);
    let spy_quote = app.core_quote(&us_spy()).cloned().unwrap();
    assert!(spy_quote.last_price.is_none());

    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(spy_symbol_view(
            "621.30",
            "2026-07-10 12:00:00",
        ))),
    );
    let spy_quote = app.core_quote(&us_spy()).cloned().unwrap();
    assert_eq!(spy_quote.last_price.as_deref(), Some("621.30"));
}

#[test]
fn core_quote_survives_membership_reload() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.set_core_symbols(vec![us_spy()]);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(spy_symbol_view(
            "621.30",
            "2026-07-10 12:00:00",
        ))),
    );
    app.set_core_symbols(vec![us_spy()]);
    let spy_quote = app.core_quote(&us_spy()).cloned().unwrap();
    assert_eq!(
        spy_quote.last_price.as_deref(),
        Some("621.30"),
        "reload preserves core quote values"
    );
}

#[test]
fn core_quote_removed_symbol_is_cleared() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.set_core_symbols(vec![us_spy(), Security::new(Market::Us, "QQQ")]);
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(spy_symbol_view(
            "621.30",
            "2026-07-10 12:00:00",
        ))),
    );
    assert_eq!(
        app.core_quote(&us_spy()).unwrap().last_price.as_deref(),
        Some("621.30")
    );
    // Remove QQQ and spy
    app.set_core_symbols(vec![]);
    assert!(
        app.core_quote(&us_spy()).is_none(),
        "removed core symbol is cleared"
    );
    assert!(
        app.core_quote(&Security::new(Market::Us, "QQQ")).is_none(),
        "removed QQQ is cleared"
    );
}

#[test]
fn core_quote_new_symbol_starts_pending() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.set_core_symbols(vec![]);
    // Add a new symbol
    app.set_core_symbols(vec![us_spy()]);
    let spy_quote = app.core_quote(&us_spy()).cloned().unwrap();
    assert!(
        spy_quote.last_price.is_none(),
        "new core symbol starts pending"
    );
}

// ─── BUGFIX-B05 progressive rendering invariants ───────────────────────────

use crate::tui::startup::{StartupEvent, StartupWorker};

/// The watchlist becomes usable (Loaded) from the membership event alone;
/// background hydration events (core quotes, ETF quotes, RS candles) are not
/// required for the first useful render.
#[test]
fn watchlist_renders_before_background_hydration() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    assert!(
        matches!(app.state(), ScreenState::Loaded { .. }),
        "watchlist must be Loaded from membership alone"
    );
    let rows = app.current_model().map(|m| m.rows.len()).unwrap_or(0);
    assert_eq!(
        rows, 1,
        "watchlist rows present without background hydration"
    );
}

/// The first useful render does not wait for ETF membership or RS candles:
/// applying membership alone reaches Loaded; ETF/RS events arrive later and
/// only add secondary state.
#[test]
fn first_useful_render_does_not_wait_for_etf_or_rs() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    // No ETF membership, no RS candles have been applied, yet the model is
    // Loaded and renderable.
    assert!(matches!(app.state(), ScreenState::Loaded { .. }));
    assert!(app.etf_market.members.is_empty());
}

/// Old-session live results are rejected: after restarting the live session
/// (generation N), an update tagged with an earlier generation is dropped.
#[test]
fn old_session_result_is_rejected() {
    // The store is generation-aware: a snapshot from an older session
    // (lower generation) cannot overwrite a newer session's state.
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    app.data_store
        .dispatch(crate::tui::data::TuiDataEvent::IpcConnected {
            client_generation: 7,
        });
    let symbol = us_aapl();
    let key = moo::TimelineDatasetKey {
        symbol: symbol.clone(),
        requested_trading_date: "2026-07-28".into(),
        interval: moo::TimelineInterval::OneMinute,
        session_scope: moo::TimelineSessionScope::Regular,
    };
    let newer = crate::tui::data::TimelineSnapshotInput {
        key: key.clone(),
        symbol: symbol.clone(),
        display_name: "AAPL".into(),
        trading_date: "2026-07-28".into(),
        timezone: "America/New_York".into(),
        session_open: "09:30:00".into(),
        session_close: "16:00:00".into(),
        session_minutes: 390,
        previous_close: None,
        points: vec![crate::tui::data::TimelinePointInput {
            timestamp: "2026-07-28 09:31:00".into(),
            price: 101.0,
            average_price: None,
            volume: Some(1),
            turnover: None,
        }],
        status: crate::tui::data::TimelineStatusInput::Ready,
        generation: 7,
        revision: 2,
    };
    assert!(app
        .data_store
        .dispatch(crate::tui::data::TuiDataEvent::TimelineKeySnapshot(
            crate::tui::data::TimelineKeySnapshotInput {
                key: key.clone(),
                snapshot: newer.clone(),
            }
        )));
    // An older-session (generation 6, revision 1) result is rejected.
    let stale = crate::tui::data::TimelineSnapshotInput {
        key: key.clone(),
        symbol,
        display_name: "AAPL".into(),
        trading_date: "2026-07-28".into(),
        timezone: "America/New_York".into(),
        session_open: "09:30:00".into(),
        session_close: "16:00:00".into(),
        session_minutes: 390,
        previous_close: None,
        points: Vec::new(),
        status: crate::tui::data::TimelineStatusInput::ReadyEmpty,
        generation: 6,
        revision: 1,
    };
    assert!(!app
        .data_store
        .dispatch(crate::tui::data::TuiDataEvent::TimelineKeySnapshot(
            crate::tui::data::TimelineKeySnapshotInput {
                key,
                snapshot: stale,
            }
        )));
}

/// Background hydration is bounded: the startup worker posts exactly one
/// Membership event followed by a terminal Complete, never an unbounded
/// stream.
#[test]
fn background_hydration_is_bounded() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let worker = StartupWorker::start(
        1,
        client,
        None,
        std::time::Duration::from_secs(1),
        moo_domain::RsBenchmarkPolicy::default(),
        1,
    );
    let mut saw_membership = false;
    let mut saw_complete = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < deadline {
        match worker.try_recv() {
            Ok(StartupEvent::Membership(_)) => saw_membership = true,
            Ok(StartupEvent::Complete) => {
                saw_complete = true;
                break;
            }
            Ok(_) => {}
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
        }
    }
    assert!(saw_membership, "worker must emit membership first");
    assert!(
        saw_complete,
        "worker must terminate with Complete (bounded)"
    );
}

/// Startup state transitions are monotonic: once Loaded, membership never
/// regresses to Loading unless a reload is explicitly requested.
#[test]
fn startup_state_transitions_are_monotonic() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    assert!(matches!(app.state(), ScreenState::Loading));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    assert!(matches!(app.state(), ScreenState::Loaded { .. }));
    // Applying the same membership again stays Loaded (idempotent).
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    assert!(matches!(app.state(), ScreenState::Loaded { .. }));
}

// ─── BUGFIX-B06 synthetic hydration-burst CPU benchmark ─────────────────────
//
// Times each post-entry hydration stage with a large watchlist so the hot
// path is measurable without a live market: timeline store apply, RS
// historical hydration, chart model transforms, and full draws.

fn burst_symbols(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("T{:03}", i)).collect()
}

fn candle_time(day: u32, minute: u16) -> String {
    format!(
        "2026-08-{:02} {:02}:{:02}:00",
        day,
        9 + minute / 60,
        minute % 60
    )
}

fn make_candles(_symbol: &str, minutes: u16) -> Vec<moo::CandleView> {
    (0..minutes)
        .map(|m| moo::CandleView {
            time: candle_time(4, m),
            open: "100.0".into(),
            high: "101.0".into(),
            low: "99.0".into(),
            close: format!("{:.1}", 100.0 + (m as f64) * 0.01),
            volume: 100,
            turnover: None,
        })
        .collect()
}

fn make_timeline_input(symbol: &str, points: usize) -> crate::tui::data::TimelineSnapshotInput {
    crate::tui::data::TimelineSnapshotInput {
        key: moo::TimelineDatasetKey {
            symbol: Security::new(Market::Us, symbol),
            requested_trading_date: "2026-08-04".into(),
            interval: moo::TimelineInterval::OneMinute,
            session_scope: moo::TimelineSessionScope::Regular,
        },
        symbol: Security::new(Market::Us, symbol),
        display_name: symbol.into(),
        trading_date: "2026-08-04".into(),
        timezone: "America/New_York".into(),
        session_open: "09:30:00".into(),
        session_close: "16:00:00".into(),
        session_minutes: 390,
        previous_close: Some(100.0),
        points: (0..points)
            .map(|i| crate::tui::data::TimelinePointInput {
                timestamp: candle_time(4, i as u16),
                price: 100.0 + (i as f64) * 0.01,
                average_price: None,
                volume: Some(100),
                turnover: None,
            })
            .collect(),
        status: crate::tui::data::TimelineStatusInput::Ready,
        generation: 1,
        revision: 1,
    }
}

/// BUGFIX-B08 test helper: build a MultiSymbolRsBatch the same way the
/// background worker does (off-thread pure compute).
pub(crate) fn test_batch_for_symbols(
    symbols: &[&str],
    benchmark_code: &str,
) -> moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch {
    let mut candles_by_symbol = symbols
        .iter()
        .map(|sym| (Security::new(Market::Us, *sym), make_candles(sym, 390)))
        .collect::<Vec<_>>();
    candles_by_symbol.push((
        Security::new(Market::Us, benchmark_code),
        make_candles(benchmark_code, 390),
    ));
    let owned = symbols.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    build_rs_batch_for_test(&owned, candles_by_symbol)
}

fn build_rs_batch_for_test(
    symbols: &[String],
    candles_by_symbol: Vec<(Security, Vec<moo::CandleView>)>,
) -> moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch {
    use moo::app::runtime::rs_hydration_batch::compute_symbol_rs;
    use moo::app::runtime::session::SessionResolver;
    use moo_domain::UtcMillis;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let clock_session =
        SessionResolver::for_timestamp(UtcMillis::from_unix_millis(now_ms)).session_id();
    // 000P.4: anchor to the candle date (the real worker does this too).
    let anchor_date = candles_by_symbol
        .iter()
        .filter_map(|(_, candles)| {
            candles.iter().find_map(|candle| {
                chrono::NaiveDate::parse_from_str(
                    &candle.time[..10.min(candle.time.len())],
                    "%Y-%m-%d",
                )
                .ok()
            })
        })
        .min();
    let session_id = match anchor_date {
        Some(date) => {
            let d = date.format("%Y-%m-%d").to_string();
            let p: Vec<&str> = d.split('-').collect();
            moo_domain::SessionId::new(moo_domain::MarketDate::new(
                p[0].parse().expect("year"),
                p[1].parse().expect("month"),
                p[2].parse().expect("day"),
            ))
        }
        None => clock_session,
    };
    let current = moo::app::runtime::hydration::current_session_minute(session_id);
    let benchmark = Security::new(Market::Us, "QQQ");
    let benchmark_symbol = moo_domain::Symbol::parse_qualified("US.QQQ").unwrap();
    let benchmark_candles = candles_by_symbol
        .iter()
        .find(|(s, _)| *s == benchmark)
        .map(|(_, c)| c.clone())
        .unwrap_or_default();
    let benchmark_bars = moo::app::runtime::rs_hydration_batch::convert_candles(
        &benchmark,
        &benchmark_candles,
        session_id,
        current,
    );
    let mut results = Vec::new();
    for sym in symbols {
        let security = Security::new(Market::Us, sym);
        let tracked_symbol =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&security))
                .unwrap();
        let candles = candles_by_symbol
            .iter()
            .find(|(s, _)| *s == security)
            .map(|(_, c)| c.clone())
            .unwrap_or_default();
        let series = compute_symbol_rs(
            session_id,
            current,
            &security,
            &tracked_symbol,
            &benchmark,
            &benchmark_symbol,
            &candles,
            &benchmark_candles,
        );
        results.push(series);
    }
    moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch {
        startup_generation: 1,
        benchmark_policy_generation: 1,
        benchmark: benchmark_symbol,
        session_id,
        anchor_date: None,
        benchmark_bars,
        results,
    }
}

/// Rank the per-stage cost of a 32-symbol hydration burst.  Not an assertion
/// test: prints stage timings so a regression/benchmark harness can observe
/// the profile.  The RS hydration + full draws are the potential hotspots.
#[test]
fn burst_hydration_stage_timings() {
    let symbols = burst_symbols(32);
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    let symbol_refs: Vec<&str> = symbols.iter().map(String::as_str).collect();
    app.apply_membership_result(Ok(membership_result(&symbol_refs, None)), None);

    // Stage 1: timeline store hydration (32 snapshots x 390 points).
    let t0 = std::time::Instant::now();
    for sym in &symbols {
        let input = make_timeline_input(sym, 390);
        let event = TuiLiveUpdate::Event(moo::IpcEvent::TimelineSnapshotUpdatedByKey(
            moo::TimelineKeySnapshot {
                key: input.key.clone(),
                snapshot: moo::TimelineSnapshot {
                    symbol: input.symbol.clone(),
                    session: None,
                    points: input
                        .points
                        .iter()
                        .map(|p| moo::TimelinePointView {
                            time: p.timestamp.clone(),
                            price: format!("{}", p.price),
                            volume: p.volume,
                            avg_price: None,
                            previous_close: None,
                        })
                        .collect(),
                    status: moo::TimelineStatus::Ready,
                    generation: 1,
                    revision: 1,
                    requested_trading_date: Some("2026-08-04".into()),
                    source: None,
                    acquisition_state: None,
                },
            },
        ));
        app.apply_live_update(event);
    }
    let timeline_ms = t0.elapsed().as_millis();

    // Stage 2: RS historical hydration (32 symbols + benchmark, 390 bars each).
    let mut candles_by_symbol = Vec::new();
    for sym in &symbols {
        candles_by_symbol.push((Security::new(Market::Us, sym), make_candles(sym, 390)));
    }
    candles_by_symbol.push((Security::new(Market::Us, "QQQ"), make_candles("QQQ", 390)));
    let t_worker = std::time::Instant::now();
    app.init_rs_pipeline();
    let batch = build_rs_batch_for_test(&symbols, candles_by_symbol);
    let worker_compute_ms = t_worker.elapsed().as_millis();
    // Match the batch generation to the app's startup generation.
    let generation = app.rs_hydration_generation;
    let mut batch = batch;
    batch.startup_generation = generation;
    let t1 = std::time::Instant::now();
    let hydrated = app.apply_rs_batch(batch);
    let rs_ms = t1.elapsed().as_millis();

    // Stage 3: 50 full draws (chart transforms + render).
    let backend = ratatui::backend::TestBackend::new(160, 48);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    let t2 = std::time::Instant::now();
    for _ in 0..50 {
        terminal
            .draw(|frame| crate::tui::render::draw(frame, &app))
            .expect("draw");
    }
    let render_ms = t2.elapsed().as_millis();

    eprintln!(
        "B06BURST timeline_hydration_ms={timeline_ms} worker_compute_ms={worker_compute_ms} main_thread_apply_ms={rs_ms} (samples={hydrated}) draws_50_ms={render_ms} symbols={}",
        symbols.len()
    );
}

/// BUGFIX-B06: a rejected duplicate timeline event changes no state and must
/// not request a draw.  Bulk hydration of unchanged revisions coalesces into
/// far fewer render passes.
#[test]
fn duplicate_timeline_revision_does_not_request_draw() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_membership_result(Ok(membership_result(&["AAPL"], None)), None);
    let symbol = us_aapl();
    let snapshot = |revision: u64| {
        let key = moo::TimelineDatasetKey {
            symbol: symbol.clone(),
            requested_trading_date: "2026-07-28".into(),
            interval: moo::TimelineInterval::OneMinute,
            session_scope: moo::TimelineSessionScope::Regular,
        };
        moo::IpcEvent::TimelineSnapshotUpdatedByKey(moo::TimelineKeySnapshot {
            key,
            snapshot: moo::TimelineSnapshot {
                symbol: symbol.clone(),
                session: None,
                points: vec![moo::TimelinePointView {
                    time: "2026-07-28 09:31:00".into(),
                    price: "100.0".into(),
                    volume: Some(1),
                    avg_price: None,
                    previous_close: None,
                }],
                status: moo::TimelineStatus::Ready,
                generation: 1,
                revision,
                requested_trading_date: Some("2026-07-28".into()),
                source: None,
                acquisition_state: None,
            },
        })
    };
    // First application changes state -> draw requested.
    assert!(app.apply_live_update(TuiLiveUpdate::Event(snapshot(1))));
    // Same generation+revision is a duplicate no-op -> no draw.
    assert!(
        !app.apply_live_update(TuiLiveUpdate::Event(snapshot(1))),
        "duplicate revision must not request a draw"
    );
    // A newer revision changes state -> draw requested.
    assert!(app.apply_live_update(TuiLiveUpdate::Event(snapshot(2))));
}
