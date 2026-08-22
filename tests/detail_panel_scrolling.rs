//! Phase 377: Detail Panel Scrolling and Viewport Control Tests

use moo::IpcEvent;
use moo::{
    CandleView, CandlesView, FeedDataStatus, KlinePeriod, Market, MarketDataQuoteDisplay,
    MarketDataQuoteSource, MarketDataView, MarketDataViewEntry, MarketDataViewError,
    MarketDataViewErrorScope, QuoteView, Security, SymbolDisplay, SymbolFeedStatus, SymbolView,
    WatchlistMarketDataView, WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
};
use moo_tui_core::tui::app::App;
use moo_tui_core::tui::input::Action;
use moo_tui_core::tui::ipc::{TuiIpcClient, TuiLiveUpdate};
use moo_tui_core::tui::model::MainPanelFocus;
use moo_tui_core::tui::render_selected_detail;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn us(s: &str) -> Security {
    Security::new(Market::Us, s)
}

fn status() -> moo::DaemonStatus {
    moo::DaemonStatus {
        opend: Default::default(),
        stats: moo_daemon_core::daemon::DaemonStats::default(),
        subscriber_count: 2,
        subscription_count: 4,
        pending_unsubscribe_count: 0,
        basic_quote_policy: moo_daemon_core::daemon::BasicQuotePolicyStats::default(),
        order_book_policy: moo_daemon_core::daemon::OrderBookPolicyStats::default(),
        ticker_policy: moo_daemon_core::daemon::TickerPolicyStats::default(),
        kline_policy: moo_daemon_core::daemon::KlinePolicyStats::default(),
        timeline_policy: moo_daemon_core::daemon::TimelinePolicyStats::default(),
        startup_feed: moo::StartupFeedStatus::Success(moo::StartupFeedAcquisitionResult {
            total_candidates: 2,
            watchlist_candidates: 2,
            restored_candidates: 0,
            open: 2,
            closed: 0,
            unknown: 0,
            fallback: 0,
            subscribed: 2,
            skipped: 0,
            decisions: vec![],
        }),
        diagnostics: moo_daemon_core::daemon::DaemonDiagnosticsStatus::default(),
        last_refresh: moo::RefreshStatus::NotRun,
        rate_limit_status: vec![],
        static_metadata_stale: false,
        static_metadata_persistence: Default::default(),
    }
}

fn mem(symbols: &[&str]) -> moo_tui_core::tui::ipc::TuiMembershipResult {
    let mut views: Vec<moo::WatchlistSymbolView> = Vec::new();
    for s in symbols {
        views.push(moo::WatchlistSymbolView {
            symbol: us(s),
            display: SymbolDisplay {
                market: "US".into(),
                code: s.to_string(),
                name: Some(s.to_string()),
                label: format!("US.{s}"),
            },
            subscribed: false,
            quote_status: FeedDataStatus::NotRequested,
            freshness: None,
        });
    }
    let c = views.len();
    let mut gs: Vec<moo::WatchlistGroupView> = Vec::new();
    if c > 0 {
        gs.push(moo::WatchlistGroupView {
            name: "T".into(),
            group_type: moo::WatchlistGroupType::Custom,
            symbol_count: c,
            symbols: views,
        })
    }
    moo_tui_core::tui::ipc::TuiMembershipResult {
        status: status(),
        watchlist: moo::WatchlistView {
            source: moo::WatchlistSource::SelectedGroups,
            load_status: if c == 0 {
                moo::WatchlistLoadStatus::Empty
            } else {
                moo::WatchlistLoadStatus::Complete
            },
            groups: gs,
            total_symbols: c,
            subscribed_count: 0,
            warnings: vec![],
        },
        groups: None,
        groups_error: None,
        requested_group: Some("T".into()),
    }
}

fn app_with(symbols: &[&str]) -> App {
    let mut a = App::new(TuiIpcClient::new("/tmp/td.sock"));
    a.apply_membership_result(Ok(mem(symbols)), None);
    a
}

fn qt(code: &str, price: &str, update_time: &str) -> SymbolView {
    let s = Security::new(Market::Us, code);
    SymbolView {
        symbol: s,
        display: SymbolDisplay {
            market: "US".into(),
            code: code.into(),
            name: Some(code.into()),
            label: format!("US.{code}"),
        },
        quote: Some(QuoteView {
            last_price: Some(price.into()),
            update_time: Some(update_time.into()),
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            change: None,
            change_rate: None,
        }),
        feed_status: SymbolFeedStatus {
            basic_quote: FeedDataStatus::Live,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: vec![],
        },
        freshness: None,
        warnings: vec![],
        rolling_3m_pct: None,
    }
}

fn bt(buf: &ratatui::buffer::Buffer) -> String {
    let mut ls: Vec<String> = Vec::new();
    for y in 0..buf.area.height {
        let l: String = (0..buf.area.width)
            .filter_map(|x| {
                let c = buf.cell((x, y)).unwrap();
                let ch = c.symbol();
                if ch == " " {
                    None
                } else {
                    Some(ch.to_string())
                }
            })
            .collect::<Vec<_>>()
            .join("");
        let t = l.trim().to_string();
        if !t.is_empty() {
            ls.push(t);
        }
    }
    ls.join("\n")
}

fn rd(app: &App, w: u16, h: u16) -> String {
    let be = TestBackend::new(w, h);
    let mut t = Terminal::new(be).unwrap();
    t.draw(|f| render_selected_detail::render_selected_detail(f, app, f.area()))
        .unwrap();
    bt(t.backend().buffer())
}

fn rf(app: &App, w: u16, h: u16) -> String {
    let be = TestBackend::new(w, h);
    let mut t = Terminal::new(be).unwrap();
    t.draw(|f| moo_tui_core::tui::render::draw(f, app)).unwrap();
    bt(t.backend().buffer())
}

fn up(app: &mut App, code: &str, price: &str, time: &str) {
    let _ = app.apply_live_update(TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(qt(
        code, price, time,
    ))));
}

fn entry_with_candles(code: &str, candle_count: u32) -> MarketDataViewEntry {
    let items: Vec<CandleView> = (1..=candle_count)
        .map(|i| CandleView {
            is_blank: false,
            time: format!("2026-07-13 11:{:02}:00", i),
            open: "150.0".into(),
            high: "151.0".into(),
            low: "149.0".into(),
            close: "150.5".into(),
            volume: 1000,
            turnover: None,
        })
        .collect();
    MarketDataViewEntry {
        security: us(code),
        snapshot: None,
        snapshot_source: None,
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("150.0".into()),
            change: None,
            change_rate: None,
        }),
        quote_source: Some(MarketDataQuoteSource::BasicQuote),
        quote_time: Some("t0".into()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![CandlesView {
            symbol: us(code),
            period: KlinePeriod::Min1,
            items,
            freshness: None,
            status: FeedDataStatus::Live,
        }],
        errors: vec![MarketDataViewError {
            scope: MarketDataViewErrorScope::Snapshot,
            message: "quote_time=t0".to_string(),
        }],
    }
}

fn entry_with_many_candles(code: &str, candle_views: u32) -> MarketDataViewEntry {
    let mut candles = Vec::new();
    for i in 0..candle_views {
        let items: Vec<CandleView> = (1..=3)
            .map(|j| CandleView {
                is_blank: false,
                time: format!("2026-07-13 11:{:02}:00", i * 3 + j),
                open: "150.0".into(),
                high: "151.0".into(),
                low: "149.0".into(),
                close: "150.5".into(),
                volume: 1000,
                turnover: None,
            })
            .collect();
        candles.push(CandlesView {
            symbol: us(code),
            period: KlinePeriod::Min1,
            items,
            freshness: None,
            status: FeedDataStatus::Live,
        });
    }
    MarketDataViewEntry {
        security: us(code),
        snapshot: None,
        snapshot_source: None,
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("150.0".into()),
            change: None,
            change_rate: None,
        }),
        quote_source: Some(MarketDataQuoteSource::BasicQuote),
        quote_time: Some("t0".into()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles,
        errors: vec![MarketDataViewError {
            scope: MarketDataViewErrorScope::Snapshot,
            message: "quote_time=t0".to_string(),
        }],
    }
}

fn apply_entry(app: &mut App, entry: MarketDataViewEntry) {
    let wlv = WatchlistMarketDataView {
        symbol_count: 1,
        view: MarketDataView {
            results: vec![entry],
        },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: None,
            group_found: true,
            total_candidates: 1,
            deduped_symbols: 1,
        },
    };
    app.apply_load_result(
        Ok(moo_tui_core::tui::ipc::TuiLoadResult {
            status: status(),
            watchlist: wlv,
            groups: None,
            groups_error: None,
        }),
        Some("T".into()),
    );
}

fn focus_detail(app: &mut App) {
    app.apply(Action::ToggleDetail);
    if app.main_panel_focus() != MainPanelFocus::DetailPanel {
        app.apply(Action::TogglePanelFocus);
    }
}

// ─── 1. detail opens at scroll offset 0 ───
#[test]
fn detail_opens_at_offset_zero() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.0", "t1");
    a.apply(Action::ToggleDetail);
    assert_eq!(a.detail_scroll().offset, 0);
}

// ─── 2. scroll down advances content ───
#[test]
fn scroll_down_advances_content() {
    let e = entry_with_candles("AAPL", 10);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    assert_eq!(a.detail_scroll().offset, 0);
    a.apply(Action::MoveDown);
    assert!(a.detail_scroll().offset > 0);
}

// ─── 3. scroll up returns toward top ───
#[test]
fn scroll_up_returns_toward_top() {
    let e = entry_with_candles("AAPL", 10);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    for _ in 0..5 {
        a.apply(Action::MoveDown);
    }
    let offset_mid = a.detail_scroll().offset;
    a.apply(Action::MoveUp);
    assert!(a.detail_scroll().offset < offset_mid);
}

// ─── 4. PageDown advances by viewport ───
#[test]
fn page_down_advances() {
    let e = entry_with_candles("AAPL", 20);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    a.apply(Action::MovePageDown);
    assert!(a.detail_scroll().offset > 1);
}

// ─── 5. PageUp moves back ───
#[test]
fn page_up_moves_back() {
    let e = entry_with_candles("AAPL", 20);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    a.apply(Action::MovePageDown);
    a.apply(Action::MovePageDown);
    let offset_down = a.detail_scroll().offset;
    a.apply(Action::MovePageUp);
    assert!(a.detail_scroll().offset < offset_down);
}

// ─── 6. Home jumps to top ───
#[test]
fn home_jumps_to_top() {
    let e = entry_with_candles("AAPL", 20);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    a.apply(Action::MovePageDown);
    a.apply(Action::MovePageDown);
    assert!(a.detail_scroll().offset > 0);
    a.apply(Action::MoveFirst);
    assert_eq!(a.detail_scroll().offset, 0);
}

// ─── 7. End jumps to bottom ───
#[test]
fn end_jumps_to_bottom() {
    let e = entry_with_candles("AAPL", 20);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    a.apply(Action::MoveLast);
    assert!(a.detail_scroll().offset > 0);
}

// ─── 8. offset never negative ───
#[test]
fn offset_never_negative() {
    let e = entry_with_candles("AAPL", 5);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    for _ in 0..10 {
        a.apply(Action::MoveUp);
    }
    assert_eq!(a.detail_scroll().offset, 0);
}

// ─── 9. offset never exceeds max ───
#[test]
fn offset_never_exceeds_max() {
    let e = entry_with_candles("AAPL", 3);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let detail_total = a.detail_total_rows().unwrap();
    for _ in 0..200 {
        a.apply(Action::MoveDown);
    }
    assert!(a.detail_scroll().offset < detail_total);
}

// ─── 10. scroll indicator shows current/total ───
#[test]
fn scroll_indicator_shows_position() {
    let e = entry_with_candles("AAPL", 15);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let t = rd(&a, 120, 20);
    assert!(
        t.contains("[") && t.contains("/"),
        "indicator should show position range"
    );
}

// ─── 11/12. candle + diagnostics rows reachable ───
#[test]
fn all_rows_reachable_through_scrolling() {
    let e = entry_with_candles("AAPL", 8);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    // Scroll enough to see candle rows (past 17 field rows)
    for _ in 0..18 {
        a.apply(Action::MoveDown);
    }
    let t_mid = rd(&a, 120, 15);
    assert!(
        t_mid.contains("Period") || t_mid.contains("Bars") || t_mid.contains("11:"),
        "candle row should be visible mid-scroll"
    );
    // Scroll to bottom to see diagnostics
    a.apply(Action::MoveLast);
    let t_end = rd(&a, 120, 15);
    assert!(
        t_end.contains("Diagnostics") || t_end.contains("snapshot:"),
        "diagnostics should be visible at bottom"
    );
}

// ─── 13. selection change resets offset ───
#[test]
fn selection_change_resets_offset() {
    let mut a = app_with(&["AAPL", "NVDA"]);
    // Load both symbols into the model
    let e1 = entry_with_candles("AAPL", 10);
    let e2 = entry_with_candles("NVDA", 10);
    a.apply_load_result(
        Ok(moo_tui_core::tui::ipc::TuiLoadResult {
            status: status(),
            watchlist: WatchlistMarketDataView {
                symbol_count: 2,
                view: MarketDataView {
                    results: vec![
                        MarketDataViewEntry {
                            security: us("AAPL"),
                            ..e1
                        },
                        MarketDataViewEntry {
                            security: us("NVDA"),
                            ..e2
                        },
                    ],
                },
                diagnostics: WatchlistMarketDataViewDiagnostics {
                    watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
                    group_name: None,
                    group_found: true,
                    total_candidates: 2,
                    deduped_symbols: 2,
                },
            },
            groups: None,
            groups_error: None,
        }),
        Some("T".into()),
    );
    focus_detail(&mut a);
    for _ in 0..10 {
        a.apply(Action::MoveDown);
    }
    assert!(
        a.detail_scroll().offset > 0,
        "offset should be non-zero after scrolling"
    );
    a.apply(Action::TogglePanelFocus);
    assert_eq!(a.main_panel_focus(), MainPanelFocus::Watchlist);
    let before = a.selected();
    let selection_action = if before == 0 {
        Action::MoveDown
    } else {
        Action::MoveUp
    };
    a.apply(selection_action);
    assert_ne!(a.selected(), before, "should have changed selection");
    assert_eq!(
        a.detail_scroll().offset,
        0,
        "offset should reset on selection change"
    );
}

// ─── 14. quote live update preserves viewport ───
#[test]
fn quote_update_preserves_viewport() {
    let e = entry_with_candles("AAPL", 10);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    for _ in 0..5 {
        a.apply(Action::MoveDown);
    }
    let offset_before = a.detail_scroll().offset;
    up(&mut a, "AAPL", "152.0", "2026-07-13 12:00:00.000");
    assert_eq!(a.detail_scroll().offset, offset_before);
}

// ─── 15/16. model rebuild clamps ───
#[test]
fn model_rebuild_clamps_offset() {
    let e = entry_with_candles("AAPL", 30);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    a.apply(Action::MoveLast);
    let offset_before = a.detail_scroll().offset;
    assert!(offset_before > 20, "End should have scrolled near bottom");
    let e_short = entry_with_candles("AAPL", 2);
    apply_entry(&mut a, e_short);
    let total_short = a.detail_total_rows().unwrap();
    assert!(a.detail_scroll().offset < total_short);
    rd(&a, 120, 15);
}

// ─── 17. no-symbol safe ───
#[test]
fn no_symbol_state_is_safe() {
    let e = entry_with_candles("AAPL", 5);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    a.apply(Action::MoveDown);
    let a_empty = app_with(&[]);
    let t = rd(&a_empty, 120, 15);
    assert!(!t.is_empty());
}

// ─── 18. narrow safe ───
#[test]
fn narrow_terminal_safe() {
    let e = entry_with_candles("AAPL", 5);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    a.apply(Action::MovePageDown);
    let t = rd(&a, 40, 15);
    assert!(!t.is_empty());
}

// ─── 19. small height safe ───
#[test]
fn small_height_safe() {
    let e = entry_with_candles("AAPL", 5);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let t = rd(&a, 120, 6);
    assert!(!t.is_empty());
}

// ─── 20. hidden detail does not intercept navigation ───
#[test]
fn hidden_detail_does_not_intercept_navigation() {
    let mut a = app_with(&["AAPL", "NVDA"]);
    assert!(!a.show_detail());
    assert_ne!(a.main_panel_focus(), MainPanelFocus::DetailPanel);
    a.apply(Action::MoveDown);
    assert_eq!(a.main_panel_focus(), MainPanelFocus::Watchlist);
}

// ─── 21. existing symbol navigation unchanged ───
#[test]
fn symbol_navigation_unchanged_when_watchlist_focused() {
    let mut a = app_with(&["AAPL", "NVDA"]);
    up(&mut a, "AAPL", "150.0", "t1");
    up(&mut a, "NVDA", "900.0", "t1");
    a.apply(Action::ToggleDetail);
    if a.main_panel_focus() == MainPanelFocus::DetailPanel {
        a.apply(Action::TogglePanelFocus);
    }
    assert_eq!(a.main_panel_focus(), MainPanelFocus::Watchlist);
    let before = a.selected();
    a.apply(Action::MoveDown);
    assert_ne!(a.selected(), before);
}

// ─── 22. raw timestamps unchanged after scrolling ───
#[test]
fn raw_timestamps_unchanged_after_scrolling() {
    let e = entry_with_candles("AAPL", 10);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    for _ in 0..5 {
        a.apply(Action::MoveDown);
    }
    a.apply(Action::MoveLast);
    let d = a.current_detail().unwrap();
    assert!(!d.candles[0].latest_time.starts_with("Market "));
    assert_eq!(d.candles[0].latest_time, "2026-07-13 11:10:00");
}

// ─── 23. Market labels visible when rows in viewport ───
#[test]
fn market_labels_visible_in_viewport() {
    let e = entry_with_candles("AAPL", 3);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let t0 = rd(&a, 120, 30);
    assert!(t0.contains("Marketupdated"));
}

#[test]
fn end_lands_on_viewport_aware_max() {
    let e = entry_with_many_candles("AAPL", 13);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let _t = rd(&a, 120, 20);
    let total = a.detail_total_rows().unwrap();
    let visible = a.detail_visible_body_rows();
    let max = total.saturating_sub(visible);
    a.apply(Action::MoveLast);
    assert_eq!(
        a.detail_scroll().offset,
        max,
        "End max: total={total}, visible={visible}"
    );
}

#[test]
fn last_viewport_is_filled() {
    let e = entry_with_many_candles("AAPL", 13);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let _t = rd(&a, 120, 20);
    a.apply(Action::MoveLast);
    let total = a.detail_total_rows().unwrap();
    let visible = a.detail_visible_body_rows();
    let max = total.saturating_sub(visible);
    let t = rd(&a, 120, 20);
    let start = max + 1;
    assert!(
        t.contains(&format!("{start}-{total}/{total}")),
        "indicator range"
    );
}

#[test]
fn move_down_cannot_exceed_viewport_max() {
    let e = entry_with_many_candles("AAPL", 13);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let _t = rd(&a, 120, 20);
    let total = a.detail_total_rows().unwrap();
    let visible = a.detail_visible_body_rows();
    let max = total.saturating_sub(visible);
    for _ in 0..200 {
        a.apply(Action::MoveDown);
    }
    assert_eq!(a.detail_scroll().offset, max);
}

#[test]
fn page_down_cannot_exceed_viewport_max() {
    let e = entry_with_many_candles("AAPL", 13);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let _t = rd(&a, 120, 20);
    let total = a.detail_total_rows().unwrap();
    let visible = a.detail_visible_body_rows();
    let max = total.saturating_sub(visible);
    for _ in 0..20 {
        a.apply(Action::MovePageDown);
    }
    assert_eq!(a.detail_scroll().offset, max);
}

#[test]
fn resize_up_clamps_excessive_offset() {
    let e = entry_with_many_candles("AAPL", 13);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    // h=12 → visible=9
    let _t = rd(&a, 120, 12);
    a.apply(Action::MoveLast);
    let total = a.detail_total_rows().unwrap();
    let max_small = total.saturating_sub(9);
    assert_eq!(a.detail_scroll().offset, max_small);
    // h=30 → visible=27
    let _t2 = rd(&a, 120, 30);
    a.apply(Action::MoveDown);
    let max_large = total.saturating_sub(27);
    assert!(a.detail_scroll().offset <= max_large);
}

#[test]
fn total_less_than_visible_is_offset_zero() {
    let e = entry_with_candles("AAPL", 1);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    // 5 candle rows + 17 fields + 2 errors = 24. h=30 visible=27 > total, max=0
    let _t = rd(&a, 120, 30);
    a.apply(Action::MoveDown);
    a.apply(Action::MoveLast);
    assert_eq!(a.detail_scroll().offset, 0);
    let t = rd(&a, 120, 30);
    assert!(!t.contains("["));
}

#[test]
fn single_body_row_no_panic() {
    let e = entry_with_candles("AAPL", 3);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    let t = rd(&a, 120, 4);
    assert!(!t.is_empty());
    a.apply(Action::MoveDown);
    a.apply(Action::MovePageDown);
    let t2 = rd(&a, 120, 4);
    assert!(!t2.is_empty());
}

// ─── 24. surrounding panels intact ───
#[test]
fn surrounding_panels_intact_with_scrolling() {
    let e = entry_with_candles("AAPL", 10);
    let mut a = app_with(&["AAPL"]);
    apply_entry(&mut a, e);
    focus_detail(&mut a);
    for _ in 0..10 {
        a.apply(Action::MoveDown);
    }
    a.apply(Action::TogglePanelFocus);
    let t = rf(&a, 120, 40);
    assert!(t.contains("Watchlist"));
    assert!(t.contains("AAPL"));
}
