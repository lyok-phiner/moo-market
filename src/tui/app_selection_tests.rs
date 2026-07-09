use super::{app_test_fixtures::*, *};
use crate::tui::input::Action;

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
