//! Phase 375 Remediation: Preserve Raw Market-Time Model Values
//!
//! Validates that model-layer market-event timestamp fields (SelectedSymbolDetail,
//! CandleDetailRow) contain exact raw OpenD values with no presentation prefixes.
//! Labels belong at render time, not in semantic data.

use moo::{
    BasicQuote, CandleView, CandlesView, FeedDataStatus, GetSnapshotSource, KlinePeriod, Market,
    MarketDataQuoteDisplay, MarketDataQuoteSource, MarketDataView, MarketDataViewEntry,
    MarketSnapshotQuote, Security, SymbolDisplay, SymbolFeedStatus, WatchlistMarketDataView,
    WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
};
use moo_tui_core::tui::model::build_loaded_model;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn sample_status() -> moo::DaemonStatus {
    moo::DaemonStatus {
        opend: Default::default(),
        static_metadata_stale: false,
        static_metadata_persistence: Default::default(),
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
    }
}

fn sample_watchlist(entry: MarketDataViewEntry) -> WatchlistMarketDataView {
    WatchlistMarketDataView {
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
    }
}

// ---------------------------------------------------------------------------
// 1. Model fields contain exact raw values, no presentation prefixes
// ---------------------------------------------------------------------------

#[test]
fn quote_detail_updated_at_equals_exact_raw_timestamp() {
    let security = Security::new(Market::Us, "AAPL");
    let entry = MarketDataViewEntry {
        security,
        snapshot: None,
        snapshot_source: Some(GetSnapshotSource::OpenD),
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("150.00".into()),
            change: None,
            change_rate: None,
        }),
        quote_source: Some(MarketDataQuoteSource::MarketSnapshot),
        quote_time: Some("2026-07-13 11:21:42".into()),
        market_snapshot: Some(MarketSnapshotQuote {
            security: Security::new(Market::Us, "AAPL"),
            name: Some("Apple".into()),
            update_time: Some("2026-07-13 11:21:42".into()),
            last_price: Some(150.0),
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            plate_valid: false,
            plate_raise_count: None,
            plate_fall_count: None,
            plate_equal_count: None,
        }),
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");

    assert_eq!(detail.updated_at, "2026-07-13 11:21:42");
    assert!(!detail.updated_at.starts_with("Market "));
}

#[test]
fn candle_latest_time_equals_exact_raw_time_key() {
    let security = Security::new(Market::Us, "AAPL");
    let candle_view = CandlesView {
        symbol: security.clone(),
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
    };
    let entry = MarketDataViewEntry {
        security,
        snapshot: None,
        snapshot_source: None,
        quote_display: None,
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![candle_view],
        errors: vec![],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");

    assert!(!detail.candles.is_empty());
    assert_eq!(detail.candles[0].latest_time, "2026-07-13 11:21:00");
    assert!(!detail.candles[0].latest_time.starts_with("Market "));
}

#[test]
fn fractional_seconds_remain_byte_for_byte_unchanged() {
    let security = Security::new(Market::Us, "AAPL");
    let raw_time = "2026-07-13 11:21:42.874";
    let entry = MarketDataViewEntry {
        security,
        snapshot: None,
        snapshot_source: Some(GetSnapshotSource::OpenD),
        quote_display: None,
        quote_source: Some(MarketDataQuoteSource::MarketSnapshot),
        quote_time: Some(raw_time.to_string()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");

    assert_eq!(detail.updated_at, raw_time);

    let time_line = detail
        .errors
        .iter()
        .find(|line| line.contains("quote_time"))
        .unwrap();
    assert_eq!(time_line, "quote_time=2026-07-13 11:21:42.874");
}

#[test]
fn sentinel_values_remain_unchanged() {
    let security = Security::new(Market::Us, "MISSING");
    let entry = MarketDataViewEntry {
        security,
        snapshot: None,
        snapshot_source: None,
        quote_display: None,
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");

    assert_eq!(detail.updated_at, "-");
    // candles may be empty or have one entry with "-" latest_time — either is fine
    if !detail.candles.is_empty() {
        assert_eq!(detail.candles[0].latest_time, "-");
    }
}

#[test]
fn snapshot_fallback_preserves_exact_raw_timestamp() {
    let security = Security::new(Market::Us, "MSFT");
    let entry = MarketDataViewEntry {
        security,
        snapshot: Some(BasicQuote {
            security: Security::new(Market::Us, "MSFT"),
            name: Some("Microsoft".into()),
            is_suspended: false,
            cur_price: 300.0,
            last_close_price: 295.0,
            open_price: 296.0,
            high_price: 301.0,
            low_price: 294.0,
            volume: 10,
            turnover: 100.0,
            turnover_rate: 0.2,
            amplitude: 0.5,
            update_time: Some("2026-07-13 09:30:00".to_string()),
            update_timestamp: Some(1751535000.0),
        }),
        snapshot_source: Some(GetSnapshotSource::Cache),
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("300.000000".into()),
            change: None,
            change_rate: None,
        }),
        quote_source: None,
        quote_time: Some("2026-07-13 09:30:00".into()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");

    assert_eq!(detail.updated_at, "2026-07-13 09:30:00");
    assert!(!detail.updated_at.starts_with("Market "));
}

// ---------------------------------------------------------------------------
// 2. Phase 374 alarm labels remain intact
// ---------------------------------------------------------------------------

#[test]
fn duplicate_tick_alarm_includes_market_and_local_labels() {
    use moo_tui_core::tui::data_integrity::DataIntegrity;

    let mut integrity = DataIntegrity::default();
    let now = std::time::Instant::now();

    let quote = moo::QuoteView {
        last_price: Some("100.00".into()),
        update_time: Some("2026-07-13 11:21:42.874".into()),
        open_price: None,
        high_price: None,
        low_price: None,
        prev_close_price: None,
        volume: None,
        turnover: None,
        change: None,
        change_rate: None,
    };

    let v1 = moo::SymbolView {
        symbol: Security::new(Market::Us, "NOW"),
        display: SymbolDisplay {
            market: "US".into(),
            code: "NOW".into(),
            name: None,
            label: "US.NOW".into(),
        },
        quote: Some(quote.clone()),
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
    };
    let v2 = v1.clone();

    integrity.check(&v1, now);
    integrity.check(&v2, now);

    let alarm = integrity.snapshot().integrity_alarm.unwrap();
    assert!(alarm.contains("market"), "alarm missing 'market' label");
    assert!(alarm.contains("local"), "alarm missing 'local' label");
    assert!(
        alarm.contains("2026-07-13 11:21:42.874"),
        "raw market time preserved in alarm"
    );
}

// ---------------------------------------------------------------------------
// 3. No model field contains Market prefix
// ---------------------------------------------------------------------------

#[test]
fn model_fields_contain_no_presentation_prefix() {
    let security = Security::new(Market::Us, "AAPL");
    let raw_time = "2026-07-13 11:21:42.874";
    let entry = MarketDataViewEntry {
        security,
        snapshot: None,
        snapshot_source: Some(GetSnapshotSource::OpenD),
        quote_display: None,
        quote_source: Some(MarketDataQuoteSource::MarketSnapshot),
        quote_time: Some(raw_time.to_string()),
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");

    assert_eq!(detail.updated_at, raw_time);
    assert!(!detail.updated_at.contains("Market "));

    for line in &detail.errors {
        assert!(!line.starts_with("Market "));
    }
    for candle in &detail.candles {
        assert!(!candle.latest_time.starts_with("Market "));
    }
}

// ---------------------------------------------------------------------------
// 4. IPC schemas unchanged
// ---------------------------------------------------------------------------

#[test]
fn no_ipc_schema_changes() {
    let heartbeat = moo::IpcEvent::Heartbeat {
        unix_ms: 1751538102123,
    };
    assert!(matches!(heartbeat, moo::IpcEvent::Heartbeat { .. }));

    let sv = moo::SymbolView {
        symbol: Security::new(Market::Us, "AAPL"),
        display: SymbolDisplay {
            market: "US".into(),
            code: "AAPL".into(),
            name: None,
            label: "US.AAPL".into(),
        },
        quote: Some(moo::QuoteView {
            update_time: Some("2026-07-13 11:21:42".into()),
            last_price: None,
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
    };
    assert_eq!(
        sv.quote.as_ref().and_then(|q| q.update_time.as_ref()),
        Some(&"2026-07-13 11:21:42".to_string())
    );
}

// ---------------------------------------------------------------------------
// 5. Currently rendered time is not ambiguous
// ---------------------------------------------------------------------------

#[test]
fn no_ambiguous_rendered_market_timestamps() {
    // The only currently rendered market-event time is the duplicate-tick alarm.
    // Verify format_title (breadth) uses local labels only.
    let local_label = moo_tui_core::tui::local_time::format_local_now();
    assert!(!local_label.contains("UTC"));

    let breadth_title = moo_tui_core::tui::market_breadth::format_title(
        "10:14:43",
        &moo_tui_core::tui::market_breadth::MarketBreadthState::Loading,
        false,
        0,
    );
    assert!(!breadth_title.contains("UTC"));
    // The title should contain the time but not "Market" as a label prefix
    assert!(!breadth_title.contains("Market updated"));
    assert!(!breadth_title.contains("Market time"));
}
