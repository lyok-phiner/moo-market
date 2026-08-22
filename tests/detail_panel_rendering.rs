//! Phase 376: Selected-Symbol Detail Panel Render Tests

use moo::IpcEvent;
use moo::{
    CandleView, CandlesView, FeedDataStatus, GetSnapshotSource, KlinePeriod, Market,
    MarketDataQuoteDisplay, MarketDataQuoteSource, MarketDataView, MarketDataViewEntry, QuoteView,
    Security, SymbolDisplay, SymbolFeedStatus, SymbolView, WatchlistMarketDataView,
    WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
};
use moo_tui_core::tui::app::App;
use moo_tui_core::tui::input::Action;
use moo_tui_core::tui::ipc::{TuiIpcClient, TuiLiveUpdate};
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

// ─── 1. main render path reaches detail ───
#[test]
fn main_render_path_contains_detail() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.0", "t1");
    a.apply(Action::ToggleDetail);
    let t = rf(&a, 120, 40);
    assert!(t.contains("AAPL"));
}

// ─── 2. selected symbol renders ───
#[test]
fn selected_symbol_shows_in_detail() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.0", "t1");
    let d = a.current_detail().unwrap();
    assert_eq!(d.symbol, "AAPL");
    let t = rd(&a, 120, 40);
    assert!(t.contains("AAPL"));
    assert!(t.contains("Name"));
}

// ─── 3. market updated label ───
#[test]
fn market_updated_label_renders() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.000000", "2026-07-13 11:21:42.874");
    assert_eq!(
        a.current_detail().unwrap().updated_at,
        "2026-07-13 11:21:42.874"
    );
    let t = rd(&a, 120, 40);
    assert!(t.contains("Marketupdated"));
    assert!(t.contains("11:21:42.874"));
}

// ─── 4. fractional seconds unmodified ───
#[test]
fn fractional_seconds_unchanged() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.0", "2026-07-13 11:21:42.874");
    assert!(a.current_detail().unwrap().updated_at.ends_with(".874"));
    let t = rd(&a, 120, 40);
    assert!(t.contains(".874"));
    assert!(!t.contains(".875"));
}

// ─── 5. market bar time label ───
#[test]
fn market_bar_time_label_renders() {
    let e = MarketDataViewEntry {
        security: us("AAPL"),
        snapshot: None,
        snapshot_source: None,
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("150.0".into()),
            change: None,
            change_rate: None,
        }),
        quote_source: Some(MarketDataQuoteSource::BasicQuote),
        quote_time: Some("2026-07-13 10:00:00".into()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![CandlesView {
            symbol: us("AAPL"),
            period: KlinePeriod::Min1,
            items: vec![CandleView {
                is_blank: false,
                time: "2026-07-13 11:21:00".into(),
                open: "150.0".into(),
                high: "151.0".into(),
                low: "149.0".into(),
                close: "150.5".into(),
                volume: 1000,
                turnover: None,
            }],
            freshness: None,
            status: FeedDataStatus::Live,
        }],
        errors: vec![],
    };
    let mut a = app_with(&["AAPL"]);
    let wlv = WatchlistMarketDataView {
        symbol_count: 1,
        view: MarketDataView { results: vec![e] },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: None,
            group_found: true,
            total_candidates: 1,
            deduped_symbols: 1,
        },
    };
    a.apply_load_result(
        Ok(moo_tui_core::tui::ipc::TuiLoadResult {
            status: status(),
            watchlist: wlv,
            groups: None,
            groups_error: None,
        }),
        Some("T".into()),
    );
    assert!(a.current_detail().unwrap().candles[0]
        .latest_time
        .contains("11:21:00"));
    let t = rd(&a, 120, 60);
    assert!(
        t.contains("Marketbar") || t.contains("Marktbartime"),
        "candle label"
    );
    assert!(t.contains("11:21:00"));
}

// ─── 6. model timestamps raw ───
#[test]
fn model_timestamps_remain_raw() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.0", "2026-07-13 11:21:42.874");
    let d = a.current_detail().unwrap();
    assert_eq!(d.updated_at, "2026-07-13 11:21:42.874");
    assert!(!d.updated_at.starts_with("Market "));
}

// ─── 7/8. pending + absent safe ───
#[test]
fn pending_and_empty_safe() {
    let a = app_with(&["AAPL"]);
    assert_eq!(a.current_detail().unwrap().updated_at, "pending");
    assert!(!rd(&a, 120, 40).is_empty());
    let a2 = app_with(&[]);
    let t2 = rd(&a2, 120, 40);
    assert!(t2.contains("SymbolDetail") || t2.contains("Nosymbolselected"));
}

// ─── 9. selection change ───
#[test]
fn selection_change_replaces_detail() {
    let mut a = app_with(&["AAPL", "NVDA"]);
    up(&mut a, "AAPL", "150.0", "2026-07-13 11:21:42.874");
    up(&mut a, "NVDA", "900.0", "2026-07-13 11:22:00.000");
    assert_eq!(a.current_detail().unwrap().symbol, "AAPL");
    let ta = rd(&a, 120, 40);
    assert!(ta.contains("AAPL"));
    assert!(ta.contains("11:21:42.874"));
    a.apply(Action::MoveDown);
    assert_eq!(a.current_detail().unwrap().symbol, "NVDA");
    let tb = rd(&a, 120, 40);
    assert!(tb.contains("NVDA"));
    assert!(tb.contains("11:22:00.000"));
    assert!(!tb.contains("11:21:42.874"));
}

// ─── 10. live quote refresh ───
#[test]
fn live_quote_update_refreshes_detail() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "100.000000", "2026-07-13 10:00:00.100");
    assert_eq!(a.current_detail().unwrap().last, "100.00");
    let tb = rd(&a, 120, 40);
    assert!(tb.contains("100.00"));
    assert!(tb.contains("10:00:00.100"));
    up(&mut a, "AAPL", "102.000000", "2026-07-13 10:01:00.200");
    assert_eq!(a.current_detail().unwrap().last, "102.00");
    let ta = rd(&a, 120, 40);
    assert!(ta.contains("102.00"));
    assert!(ta.contains("10:01:00.200"));
    assert!(!ta.contains("100.00"));
}

// ─── 11. candle data in detail ───
#[test]
fn candle_data_present_in_detail() {
    let e = MarketDataViewEntry {
        security: us("AAPL"),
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
            symbol: us("AAPL"),
            period: KlinePeriod::Min1,
            items: vec![CandleView {
                is_blank: false,
                time: "2026-07-13 11:21:00".into(),
                open: "150.0".into(),
                high: "151.0".into(),
                low: "149.0".into(),
                close: "150.5".into(),
                volume: 1000,
                turnover: None,
            }],
            freshness: None,
            status: FeedDataStatus::Live,
        }],
        errors: vec![],
    };
    let mut a = app_with(&["AAPL"]);
    let wlv = WatchlistMarketDataView {
        symbol_count: 1,
        view: MarketDataView { results: vec![e] },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: None,
            group_found: true,
            total_candidates: 1,
            deduped_symbols: 1,
        },
    };
    a.apply_load_result(
        Ok(moo_tui_core::tui::ipc::TuiLoadResult {
            status: status(),
            watchlist: wlv,
            groups: None,
            groups_error: None,
        }),
        Some("T".into()),
    );
    let d = a.current_detail().unwrap();
    assert!(!d.candles.is_empty());
    assert_eq!(d.candles[0].latest_time, "2026-07-13 11:21:00");
    let t = rd(&a, 120, 60);
    assert!(t.contains("Market") && t.contains("11:21:00"));
}

// ─── 12. candle refresh via model rebuild ───
#[test]
fn candle_model_rebuild_refreshes_rendered_detail() {
    let items_before: Vec<CandleView> = (1..=20)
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
    let e_before = MarketDataViewEntry {
        security: us("AAPL"),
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
            symbol: us("AAPL"),
            period: KlinePeriod::Min1,
            items: items_before,
            freshness: None,
            status: FeedDataStatus::Live,
        }],
        errors: vec![],
    };
    let items_after: Vec<CandleView> = (1..=21)
        .map(|i| CandleView {
            is_blank: false,
            time: format!("2026-07-13 11:{:02}:00", i),
            open: "151.0".into(),
            high: "152.0".into(),
            low: "150.0".into(),
            close: "151.5".into(),
            volume: 2000,
            turnover: None,
        })
        .collect();
    let e_after = MarketDataViewEntry {
        security: us("AAPL"),
        snapshot: None,
        snapshot_source: None,
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("151.0".into()),
            change: None,
            change_rate: None,
        }),
        quote_source: Some(MarketDataQuoteSource::BasicQuote),
        quote_time: Some("t1".into()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![CandlesView {
            symbol: us("AAPL"),
            period: KlinePeriod::Min1,
            items: items_after,
            freshness: None,
            status: FeedDataStatus::Live,
        }],
        errors: vec![],
    };
    let mut a = app_with(&["AAPL"]);
    let wlv_before = WatchlistMarketDataView {
        symbol_count: 1,
        view: MarketDataView {
            results: vec![e_before],
        },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: None,
            group_found: true,
            total_candidates: 1,
            deduped_symbols: 1,
        },
    };
    a.apply_load_result(
        Ok(moo_tui_core::tui::ipc::TuiLoadResult {
            status: status(),
            watchlist: wlv_before,
            groups: None,
            groups_error: None,
        }),
        Some("T".into()),
    );
    let d1 = a.current_detail().unwrap();
    assert_eq!(d1.symbol, "AAPL");
    assert_eq!(d1.candles[0].bars, "20");
    assert_eq!(d1.candles[0].latest_time, "2026-07-13 11:20:00");
    assert!(!d1.candles[0].latest_time.starts_with("Market "));
    let t1 = rd(&a, 120, 60);
    assert!(t1.contains("20"));
    assert!(t1.contains("11:20:00"));

    let wlv_after = WatchlistMarketDataView {
        symbol_count: 1,
        view: MarketDataView {
            results: vec![e_after],
        },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: None,
            group_found: true,
            total_candidates: 1,
            deduped_symbols: 1,
        },
    };
    a.apply_load_result(
        Ok(moo_tui_core::tui::ipc::TuiLoadResult {
            status: status(),
            watchlist: wlv_after,
            groups: None,
            groups_error: None,
        }),
        Some("T".into()),
    );
    let d2 = a.current_detail().unwrap();
    assert_eq!(d2.symbol, "AAPL");
    assert_eq!(d2.candles[0].bars, "21");
    assert_eq!(d2.candles[0].latest_time, "2026-07-13 11:21:00");
    assert!(!d2.candles[0].latest_time.starts_with("Market "));
    let t2 = rd(&a, 120, 60);
    assert!(t2.contains("21"));
    assert!(t2.contains("11:21:00"));
    assert!(!t2.contains("11:20:00"));
}

// ─── 13. diagnostics without mutation ───
#[test]
fn diagnostics_renders_without_mutation() {
    let e = MarketDataViewEntry {
        security: us("AAPL"),
        snapshot: None,
        snapshot_source: Some(GetSnapshotSource::OpenD),
        quote_display: None,
        quote_source: Some(MarketDataQuoteSource::MarketSnapshot),
        quote_time: Some("2026-07-13 11:21:42".into()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let mut a = app_with(&["AAPL"]);
    let wlv = WatchlistMarketDataView {
        symbol_count: 1,
        view: MarketDataView { results: vec![e] },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: None,
            group_found: true,
            total_candidates: 1,
            deduped_symbols: 1,
        },
    };
    a.apply_load_result(
        Ok(moo_tui_core::tui::ipc::TuiLoadResult {
            status: status(),
            watchlist: wlv,
            groups: None,
            groups_error: None,
        }),
        Some("T".into()),
    );
    let db = a.current_detail().unwrap().clone();
    let err = db.errors.clone();
    rd(&a, 120, 40);
    assert_eq!(a.current_detail().unwrap().errors, err, "model not mutated");
}

// ─── 14/15. narrow + small safe ───
#[test]
fn edge_safe() {
    let a = app_with(&["AAPL"]);
    assert!(!rd(&a, 40, 20).is_empty());
    assert!(!rd(&a, 80, 8).is_empty());
}

// ─── 16. no-symbol explicit ───
#[test]
fn empty_detail_explicit() {
    let mut a = app_with(&[]);
    a.apply(Action::ToggleDetail);
    assert!(!rf(&a, 120, 40).is_empty());
}

// ─── 17. surrounding panels intact ───
#[test]
fn panels_intact_with_detail() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.0", "t1");
    a.apply(Action::ToggleDetail);
    let t = rf(&a, 120, 40);
    assert!(t.contains("Watchlist"));
    assert!(t.contains("AAPL"));
}

#[test]
fn panels_intact_without_detail() {
    let mut a = app_with(&["AAPL"]);
    up(&mut a, "AAPL", "150.0", "t1");
    assert!(!a.show_detail());
    let t = rf(&a, 120, 40);
    assert!(t.contains("Watchlist"));
    assert!(!t.contains("SymbolDetail"));
}
