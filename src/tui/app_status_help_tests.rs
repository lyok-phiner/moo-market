use super::{app_test_fixtures::*, *};
use crate::{
    config::ThemeName,
    tui::{input::Action, ipc_live::TuiLiveUpdate, render, theme},
    FeedDataStatus, IpcEvent, Market, QuoteView, Security, SymbolDisplay, SymbolFeedStatus,
    SymbolView,
};

fn rendered(app: &App, width: u16, height: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| render::draw(frame, app))
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>()
}

/// Collect every foreground Color that is not Reset from the rendered buffer.
fn rendered_fg_colors(app: &App, width: u16, height: u16) -> Vec<ratatui::style::Color> {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| render::draw(frame, app))
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.fg)
        .filter(|c| *c != ratatui::style::Color::Reset)
        .collect()
}

#[test]
fn interactive_theme_cycle_changes_rendered_styles() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::with_theme(client, ThemeName::HighContrast);
    app.set_core_symbols(vec![crate::Security::new(crate::Market::Us, "SPY")]);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);

    let colors_before = rendered_fg_colors(&app, 120, 36);
    // Apply three theme cycles and check that rendered foregrounds change
    app.apply(Action::CycleTheme);
    let colors_after = rendered_fg_colors(&app, 120, 36);
    // The set of foreground colors should differ between themes
    let before_set: std::collections::HashSet<_> = colors_before.iter().collect();
    let after_set: std::collections::HashSet<_> = colors_after.iter().collect();
    assert_ne!(
        before_set, after_set,
        "rendered foreground colors must change when theme cycles"
    );
    // Classic theme uses DarkGray borders while high_contrast uses Gray
    assert!(
        after_set.contains(&ratatui::style::Color::DarkGray),
        "classic theme must include DarkGray"
    );
}

#[allow(dead_code)]
fn render_core_fg_set(
    app: &App,
    width: u16,
    height: u16,
) -> std::collections::HashSet<ratatui::style::Color> {
    use ratatui::{backend::TestBackend, Terminal};
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| render::draw(frame, app))
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.fg)
        .filter(|c| *c != ratatui::style::Color::Reset)
        .collect()
}

fn app_with_core_quote(symbol: &str, price: &str, change: &str) -> App {
    app_with_core_quote_theme(symbol, price, change, ThemeName::HighContrast)
}

fn app_with_core_quote_theme(
    symbol: &str,
    price: &str,
    change: &str,
    theme_name: ThemeName,
) -> App {
    let mut app = App::with_theme(TuiIpcClient::new("/tmp/test.sock"), theme_name);
    let sec = Security::new(Market::Us, symbol);
    app.set_core_symbols(vec![sec.clone()]);
    let sv = SymbolView {
        display: SymbolDisplay {
            market: "US".to_string(),
            code: symbol.to_string(),
            name: Some(symbol.to_string()),
            label: format!("US.{symbol}"),
        },
        symbol: sec,
        quote: Some(QuoteView {
            last_price: Some(price.to_string()),
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            change: None,
            change_rate: Some(change.to_string()),
            update_time: None,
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
    };
    super::app_live::test_support::apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(sv)),
    );
    app
}

#[test]
fn core_etf_positive_value_uses_active_theme_positive() {
    let app = app_with_core_quote("SPY", "754.95", "0.43");
    let t = theme::theme_by_name(ThemeName::HighContrast);
    let fgs = render_core_fg_set(&app, 120, 36);
    assert!(
        fgs.contains(&t.positive),
        "positive ETF must use positive color, got {:?}",
        fgs
    );
}

#[test]
fn core_etf_negative_value_uses_active_theme_negative() {
    let app = app_with_core_quote("IWM", "295.99", "-0.42");
    let t = theme::theme_by_name(ThemeName::HighContrast);
    let fgs = render_core_fg_set(&app, 120, 36);
    assert!(
        fgs.contains(&t.negative),
        "negative ETF must use negative color, got {:?}",
        fgs
    );
}

#[test]
fn core_etf_zero_value_uses_neutral() {
    let app = app_with_core_quote("SPY", "100.00", "0.00");
    let t = theme::theme_by_name(ThemeName::HighContrast);
    let fgs = render_core_fg_set(&app, 120, 36);
    assert!(
        fgs.contains(&t.neutral),
        "zero ETF must use neutral color, got {:?}",
        fgs
    );
}

#[test]
fn core_etf_missing_value_uses_pending() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.set_core_symbols(vec![Security::new(Market::Us, "SPY")]);
    let t = theme::theme_by_name(ThemeName::HighContrast);
    let fgs = render_core_fg_set(&app, 120, 36);
    assert!(
        fgs.contains(&t.pending),
        "pending ETF must use pending color, got {:?}",
        fgs
    );
}

#[test]
fn core_etf_symbol_remains_symbol_color() {
    let app = app_with_core_quote("SPY", "754.95", "0.43");
    let t = theme::theme_by_name(ThemeName::HighContrast);
    let fgs = render_core_fg_set(&app, 120, 36);
    assert!(
        fgs.contains(&t.symbol),
        "symbol must remain yellow, got {:?}",
        fgs
    );
}

#[test]
fn core_etf_gain_loss_uses_selected_theme() {
    for name in [
        ThemeName::HighContrast,
        ThemeName::Classic,
        ThemeName::ColorblindSafe,
    ] {
        let app_pos = app_with_core_quote_theme("SPY", "754.95", "0.43", name);
        let app_neg = app_with_core_quote_theme("IWM", "295.99", "-0.42", name);
        let t = theme::theme_by_name(name);
        let fgs_pos = render_core_fg_set(&app_pos, 120, 36);
        let fgs_neg = render_core_fg_set(&app_neg, 120, 36);
        assert!(
            fgs_pos.contains(&t.positive),
            "{:?} positive must use {:?}, got {:?}",
            name,
            t.positive,
            fgs_pos
        );
        assert!(
            fgs_neg.contains(&t.negative),
            "{:?} negative must use {:?}, got {:?}",
            name,
            t.negative,
            fgs_neg
        );
    }
}

#[test]
fn cycle_theme_is_session_only_and_preserves_state() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::with_theme(client, ThemeName::HighContrast);
    app.set_core_symbols(vec![crate::Security::new(crate::Market::Us, "SPY")]);
    let configured = app.configured_theme_name();
    let core_symbols = app.core_symbols().to_vec();

    assert!(!app.apply(Action::CycleTheme));
    assert_eq!(app.active_theme_name(), ThemeName::Classic);
    assert_eq!(app.configured_theme_name(), configured);
    assert_eq!(app.core_symbols(), core_symbols);
    assert_eq!(app.theme_feedback(), Some("Theme: classic"));
    app.apply(Action::CycleTheme);
    assert_eq!(app.active_theme_name(), ThemeName::ColorblindSafe);
    app.apply(Action::CycleTheme);
    assert_eq!(app.active_theme_name(), ThemeName::HighContrast);
}

#[test]
fn toggle_status_and_quit_are_hardened() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    assert!(!app.show_status());
    assert!(!app.apply(Action::ToggleStatus));
    assert!(app.show_status());
    assert!(app.apply(Action::Quit));
}

#[test]
fn default_layout_hides_header_and_diagnostics() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(
        Ok(load_result(&["AAPL", "NVDA"], Some("Tech"), true)),
        Some("Tech".into()),
    );
    let out = rendered(&app, 100, 30);
    assert!(!out.contains("Header"));
    assert!(!out.contains("Diagnostics"));
    assert!(out.contains("Watchlist (Tech)"));
    assert!(!out.contains("Selected Symbol Detail"));
}

#[test]
fn default_watchlist_is_high_density_scanner() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    let out = rendered(&app, 100, 24);
    assert!(out.contains("Symbol"));
    assert!(out.contains("Last"));
    assert!(out.contains("Change%"));
    assert!(out.contains("+1.01%"));
    assert!(!out.contains("Selected Symbol Detail"));
}

#[test]
fn diagnostics_toggle_shows_and_hides_panel_without_selection_change() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    app.apply(Action::MoveDown);
    assert_eq!(app.selected(), 1);
    assert!(!rendered(&app, 100, 30).contains("Diagnostics"));
    app.apply(Action::ToggleStatus);
    assert!(rendered(&app, 100, 30).contains("Diagnostics"));
    assert_eq!(app.selected(), 1);
    app.apply(Action::ToggleStatus);
    assert!(!rendered(&app, 100, 30).contains("Diagnostics"));
    assert_eq!(app.selected(), 1);
}

#[test]
fn hidden_diagnostics_consumes_no_layout_height_and_watchlist_expands() {
    let symbols = [
        "AAPL", "NVDA", "MSFT", "META", "GOOG", "AMZN", "TSLA", "AMD", "AVGO", "CRM", "ORCL",
        "ADBE", "INTC", "QCOM", "NFLX", "SHOP", "SNOW", "MDB",
    ];
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&symbols, None, true)), None);
    let compact = rendered(&app, 100, 26);
    app.apply(Action::ToggleStatus);
    let expanded = rendered(&app, 100, 26);
    let compact_rows = symbols.iter().filter(|s| compact.contains(**s)).count();
    let expanded_rows = symbols.iter().filter(|s| expanded.contains(**s)).count();
    assert!(
        compact_rows >= expanded_rows,
        "compact={compact_rows} expanded={expanded_rows}"
    );
}

#[test]
fn small_terminal_layout_remains_safe() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    let out = rendered(&app, 40, 6);
    assert!(out.contains("Watchlist") || out.contains("Selected"));
}

#[test]
fn persisted_diagnostics_visibility_is_not_restored_on_startup() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_preferences(
        &crate::tui::preferences::TuiUiPreferences {
            show_status: true,
            ..Default::default()
        },
        None,
    );
    assert!(!app.show_status());
}

#[test]
fn diagnostics_toggle_preserves_loaded_state_and_live_diagnostics() {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    let before = app.live_event_diagnostics_snapshot();
    app.apply(Action::ToggleStatus);
    app.apply(Action::ToggleStatus);
    assert!(app.current_model().is_some());
    assert_eq!(
        app.live_event_diagnostics_snapshot().total_symbol_updates,
        before.total_symbol_updates
    );
}

#[test]
fn help_toggle_does_not_clear_loaded_rows() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert!(app.current_model().is_some());
    let row_count = app.current_model().unwrap().rows.len();
    // Toggle help on
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
    // Toggle help off
    app.apply(Action::ToggleHelp);
    assert!(!app.show_help());
    // Rows should still be present
    assert!(app.current_model().is_some());
    assert_eq!(app.current_model().unwrap().rows.len(), row_count);
}

#[test]
fn help_toggle_does_not_change_group() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
    assert_eq!(app.current_group(), Some("Tech"));
    app.apply(Action::ToggleHelp);
    assert!(!app.show_help());
    assert_eq!(app.current_group(), Some("Tech"));
}

#[test]
fn help_toggle_closes_picker() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    // Open picker
    app.apply(Action::OpenPicker);
    assert!(app.picker_open());
    // Toggle help should close picker and open help
    app.apply(Action::ToggleHelp);
    assert!(!app.picker_open());
    assert!(app.show_help());
    // Close help
    app.apply(Action::ToggleHelp);
    assert!(!app.show_help());
}

#[test]
fn help_open_from_loaded_state() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert!(!app.show_help());
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
    // Selection unchanged
    assert_eq!(app.selected(), 0);
    // Diagnostics visibility unchanged
    assert!(!app.show_status());
}

#[test]
fn help_opens_from_empty_state() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&[], None, true)), None);
    assert!(!app.show_help());
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
}

#[test]
fn help_opens_from_error_state() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Err("offline".to_string()), None);
    match app.state() {
        ScreenState::Error { .. } => {}
        other => panic!("expected error state, got {other:?}"),
    }
    assert!(!app.show_help());
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
}
