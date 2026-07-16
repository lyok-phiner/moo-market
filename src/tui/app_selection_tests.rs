use super::{app_test_fixtures::*, *};
use crate::{
    tui::input::Action,
    tui::model::{VisibleWatchlistFocus, WatchlistFocus},
};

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
        Some("AAPL")
    );
}

#[test]
fn app_defaults_to_primary_watchlist_focus() {
    let app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    assert_eq!(app.active_watchlist_focus(), WatchlistFocus::Primary);
}

#[test]
fn tab_cycles_major_panels_and_w_toggles_watchlist_local_focus() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
    // w toggles Tabs/Symbols local focus when on Watchlist
    app.apply(Action::FocusWatchlistPanel);
    assert_eq!(app.visible_watchlist_focus(), VisibleWatchlistFocus::Groups);
    app.apply(Action::FocusWatchlistPanel);
    assert_eq!(
        app.visible_watchlist_focus(),
        VisibleWatchlistFocus::Symbols
    );
    assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
    // Tab cycles panels globally (Industry cycle removed)
    app.apply(Action::TogglePanelFocus);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::PeriodRank);
    app.apply(Action::TogglePanelFocus);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
}

#[test]
fn selected_detail_updates_when_selection_changes() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("AAPL")
    );
    app.apply(Action::MoveDown);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("NVDA")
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
        Some("NVDA")
    );
    app.apply_load_result(
        Ok(load_result(&["MSFT"], Some("Growth"), true)),
        Some("Growth".to_string()),
    );
    assert_eq!(app.selected(), 0);
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("MSFT")
    );
}

#[test]
fn w_focuses_watchlist_from_other_panels_and_toggles_local_focus() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    // From Watchlist, w toggles Tabs/Symbols
    assert_eq!(
        app.visible_watchlist_focus(),
        VisibleWatchlistFocus::Symbols
    );
    app.apply(Action::FocusWatchlistPanel);
    assert_eq!(app.visible_watchlist_focus(), VisibleWatchlistFocus::Groups);
    app.apply(Action::FocusWatchlistPanel);
    assert_eq!(
        app.visible_watchlist_focus(),
        VisibleWatchlistFocus::Symbols
    );
    // From other panel, w focuses Watchlist and resets to Symbols
    app.main_panel_focus = MainPanelFocus::PeriodRank;
    app.apply(Action::FocusWatchlistPanel);
    assert_eq!(app.main_panel_focus(), MainPanelFocus::Watchlist);
    assert_eq!(
        app.visible_watchlist_focus(),
        VisibleWatchlistFocus::Symbols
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
        Some("NVDA")
    );
    app.apply_load_result(Err("reload failed".to_string()), Some("Tech".to_string()));
    assert_eq!(
        app.current_detail().map(|d| d.symbol.as_str()),
        Some("NVDA")
    );
    assert_eq!(app.last_error(), Some("reload failed"));
}
