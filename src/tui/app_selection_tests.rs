use std::time::{Duration, Instant};

use super::{app_test_fixtures::*, *};
use crate::{tui::input::Action, tui::model::WatchlistFocus, Market, Security};

#[test]
fn selection_remains_in_bounds_after_group_reload() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&["AAPL", "NVDA", "MSFT"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    app.apply(Action::MoveDown);
    app.apply(Action::MoveDown);
    assert_eq!(app.selected(), 2);
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Growth"), true)),
        Some("Growth".to_string()),
    );
    assert_eq!(app.selected(), 0);
    assert_eq!(app.current_group(), Some("Growth"));
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("US.AAPL")
    );
}

#[test]
fn app_defaults_to_primary_watchlist_focus() {
    let app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    assert_eq!(app.active_watchlist_focus(), WatchlistFocus::Primary);
}

#[test]
fn tab_toggles_active_watchlist_focus() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);

    app.apply(Action::ToggleWatchlistFocus);
    assert_eq!(app.active_watchlist_focus(), WatchlistFocus::Secondary);

    app.apply(Action::ToggleWatchlistFocus);
    assert_eq!(app.active_watchlist_focus(), WatchlistFocus::Primary);
}

#[test]
fn focus_toggle_clears_secondary_feed_context() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));
    app.schedule_next_secondary_feed_refresh_at(Instant::now());

    app.apply(Action::ToggleWatchlistFocus);

    assert!(app.secondary_feeds().is_none());
    assert!(app.secondary_feeds_security.is_none());
    assert!(!app.secondary_feed_next_refresh_scheduled());
}

#[test]
fn selected_detail_updates_when_selection_changes() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("US.AAPL")
    );
    app.apply(Action::MoveDown);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("US.NVDA")
    );
}

#[test]
fn page_and_boundary_navigation_update_selection() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(
            &[
                "AAPL", "NVDA", "MSFT", "TSLA", "META", "AMD", "INTC", "ORCL", "CRM", "ADBE",
                "AVGO", "QCOM",
            ],
            None,
            true,
        )),
        None,
    );

    app.apply(Action::MovePageDown);
    assert_eq!(app.selected(), 10);
    app.apply(Action::MovePageDown);
    assert_eq!(app.selected(), 11);
    app.apply(Action::MoveFirst);
    assert_eq!(app.selected(), 0);
    app.apply(Action::MoveLast);
    assert_eq!(app.selected(), 11);
    app.apply(Action::MovePageUp);
    assert_eq!(app.selected(), 1);
    app.apply(Action::MovePageUp);
    assert_eq!(app.selected(), 0);
}

#[test]
fn page_navigation_clears_secondary_feed_context() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(
            &[
                "AAPL", "NVDA", "MSFT", "TSLA", "META", "AMD", "INTC", "ORCL", "CRM", "ADBE",
                "AVGO", "QCOM",
            ],
            None,
            true,
        )),
        None,
    );
    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));
    app.schedule_next_secondary_feed_refresh_at(Instant::now());

    app.apply(Action::MovePageDown);

    assert_eq!(app.selected(), 10);
    assert!(app.secondary_feeds().is_none());
    assert!(app.secondary_feeds_security.is_none());
    assert!(!app.secondary_feed_next_refresh_scheduled());
}

#[test]
fn detail_panel_updates_after_group_reload() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&["AAPL", "NVDA"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    app.apply(Action::MoveDown);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("US.NVDA")
    );
    app.apply_load_result(
        Ok(load_result(&["MSFT"], Some("Growth"), true)),
        Some("Growth".to_string()),
    );
    assert_eq!(app.selected(), 0);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("US.MSFT")
    );
}

#[test]
fn reload_failure_preserves_prior_detail_context_when_rows_are_preserved() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    app.apply(Action::MoveDown);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("US.NVDA")
    );
    app.apply_load_result(Err("reload failed".to_string()), Some("Tech".to_string()));
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("US.NVDA")
    );
    assert_eq!(app.last_error(), Some("reload failed"));
}

#[test]
fn detail_feed_cache_is_current_for_selected_symbol() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);

    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));
    assert!(app.secondary_feeds_current_for_selection());

    app.apply(Action::MoveDown);
    assert!(!app.secondary_feeds_current_for_selection());
    assert!(app.secondary_feeds().is_none());
    assert!(app.secondary_feeds_security.is_none());
}

#[test]
fn stale_detail_feed_cache_is_not_current_for_new_selection() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);

    app.secondary_feeds = Some(empty_secondary_feed("US.NVDA"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "NVDA"));
    assert!(!app.secondary_feeds_current_for_selection());
}

#[test]
fn secondary_feed_refresh_schedule_is_deterministic() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));

    let now = Instant::now();
    app.schedule_next_secondary_feed_refresh_at(now);

    assert!(!app.secondary_feeds_due_at(now + Duration::from_millis(999)));
    assert!(app.secondary_feeds_due_at(now + Duration::from_secs(1)));
    assert_eq!(
        app.secondary_feed_poll_timeout_at(now + Duration::from_millis(400)),
        Duration::from_millis(600)
    );
    assert_eq!(
        app.secondary_feed_poll_timeout_at(now + Duration::from_secs(2)),
        Duration::from_millis(1)
    );
}

#[test]
fn hidden_secondary_feed_panel_is_not_due_for_refresh() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));
    app.schedule_next_secondary_feed_refresh_at(Instant::now() - Duration::from_secs(10));

    app.show_help = true;

    assert!(!app.secondary_feeds_visible_for_refresh());
    assert!(!app.secondary_feeds_due_at(Instant::now()));
}

#[test]
fn selection_change_clears_detail_owner_and_deadline() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));
    app.schedule_next_secondary_feed_refresh_at(Instant::now());

    app.apply(Action::MoveDown);

    assert!(app.secondary_feeds().is_none());
    assert!(app.secondary_feeds_security.is_none());
    assert!(!app.secondary_feed_next_refresh_scheduled());
}

#[test]
fn reload_selection_change_clears_detail_owner_and_deadline() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    app.apply(Action::MoveDown);
    app.secondary_feeds = Some(empty_secondary_feed("US.NVDA"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "NVDA"));
    app.schedule_next_secondary_feed_refresh_at(Instant::now());

    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);

    assert_eq!(app.selected(), 0);
    assert!(app.secondary_feeds().is_none());
    assert!(app.secondary_feeds_security.is_none());
    assert!(!app.secondary_feed_next_refresh_scheduled());
}

#[test]
fn same_symbol_does_not_disable_future_scheduled_refresh() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));
    let now = Instant::now();
    app.schedule_next_secondary_feed_refresh_at(now - Duration::from_secs(2));

    assert!(app.secondary_feeds_current_for_selection());
    assert!(app.secondary_feeds_due_at(now));
}

#[test]
fn poll_timeout_does_not_busy_spin_when_refresh_is_hidden() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.secondary_feeds = Some(empty_secondary_feed("US.AAPL"));
    app.secondary_feeds_security = Some(Security::new(Market::Us, "AAPL"));
    let now = Instant::now();
    app.schedule_next_secondary_feed_refresh_at(now - Duration::from_secs(2));
    app.show_help = true;

    assert_eq!(
        app.secondary_feed_poll_timeout_at(now),
        Duration::from_secs(1)
    );
}

#[test]
fn manual_d_load_schedules_next_refresh() {
    let client = TuiIpcClient::new("/tmp/moo-phase274-no-daemon.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);

    app.apply(Action::RefreshDetailFeeds);

    assert!(app.secondary_feeds().is_some());
    assert!(app.secondary_feeds_current_for_selection());
    assert!(app.secondary_feed_next_refresh_scheduled());
}

#[test]
fn selected_detail_exposes_candle_errors() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(super::super::ipc::TuiLoadResult {
            status: sample_status(4, 2),
            watchlist: sample_watchlist_with_candle_error(),
            groups: Some(sample_groups_view()),
            groups_error: None,
        }),
        None,
    );
    let detail = app.current_detail().expect("detail");
    assert_eq!(detail.candles[0].error, "kline failed");
    assert!(detail.errors.contains(&"15m: kline failed".to_string()));
}
