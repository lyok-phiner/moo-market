use super::{model_test_fixtures::*, *};
use moo::{
    BasicQuote, CandleView, CandlesView, DataFreshness, FeedDataStatus, GetSnapshotSource,
    KlinePeriod, Market, MarketDataQuoteDisplay, MarketDataView, MarketDataViewEntry,
    MarketDataViewError, MarketDataViewErrorScope, Security, WatchlistMarketDataView,
    WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
};

#[test]
fn converts_watchlist_market_data_view_to_rows() {
    let security = Security::new(Market::Us, "AAPL");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: Some(BasicQuote {
            security: security.clone(),
            name: Some("Apple".to_string()),
            is_suspended: false,
            cur_price: 210.5,
            last_close_price: 209.1,
            open_price: 209.0,
            high_price: 211.0,
            low_price: 208.8,
            volume: 10,
            turnover: 100.0,
            turnover_rate: 0.2,
            amplitude: 0.5,
            update_time: Some("2026-06-27 10:00:00".to_string()),
            update_timestamp: Some(1.0),
        }),
        snapshot_source: Some(GetSnapshotSource::OpenD),
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("210.500000".to_string()),
            change: Some("1.400000".to_string()),
            change_rate: Some("0.669536".to_string()),
        }),
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![
            CandlesView {
                symbol: security.clone(),
                period: KlinePeriod::Min3,
                items: vec![CandleView {
                    is_blank: false,
                    time: "t1".to_string(),
                    open: "1".to_string(),
                    high: "2".to_string(),
                    low: "1".to_string(),
                    close: "2".to_string(),
                    volume: 5,
                    turnover: None,
                }],
                freshness: Some(DataFreshness {
                    last_update_ms: Some(1),
                    age_ms: Some(2),
                    stale_after_ms: 3,
                    is_stale: false,
                }),
                status: FeedDataStatus::Live,
            },
            CandlesView {
                symbol: security.clone(),
                period: KlinePeriod::Min15,
                items: vec![],
                freshness: None,
                status: FeedDataStatus::SubscribedNoData,
            },
            CandlesView {
                symbol: security,
                period: KlinePeriod::Min60,
                items: vec![],
                freshness: None,
                status: FeedDataStatus::SubscribedNoData,
            },
        ],
        errors: Vec::new(),
    };

    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    assert_eq!(model.rows.len(), 1);
    let row = &model.rows[0];
    assert_eq!(row.symbol, "AAPL");
    assert_eq!(row.last, "210.50");
    assert_eq!(row.change, "1.40");
    assert_eq!(row.change_rate, "+0.67%");
    assert_eq!(row.snapshot_source, "OpenD");
    assert_eq!(row.min3, "1");
    assert_eq!(row.min15, "0");
    assert_eq!(row.min60, "0");
    assert_eq!(row.errors, "-");
}

#[test]
fn selected_detail_model_from_full_snapshot_and_quote_display() {
    let security = Security::new(Market::Us, "AAPL");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: Some(BasicQuote {
            security: security.clone(),
            name: Some("Apple".to_string()),
            is_suspended: false,
            cur_price: 210.5,
            last_close_price: 209.1,
            open_price: 209.0,
            high_price: 211.0,
            low_price: 208.8,
            volume: 10,
            turnover: 100.0,
            turnover_rate: 0.2,
            amplitude: 0.5,
            update_time: Some("2026-06-27 10:00:00".to_string()),
            update_timestamp: Some(1.0),
        }),
        snapshot_source: Some(GetSnapshotSource::OpenD),
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("210.500000".to_string()),
            change: Some("1.400000".to_string()),
            change_rate: Some("0.669536".to_string()),
        }),
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![CandlesView {
            symbol: security,
            period: KlinePeriod::Min3,
            items: vec![CandleView {
                is_blank: false,
                time: "2026-06-27 10:00:00".to_string(),
                open: "1".to_string(),
                high: "2".to_string(),
                low: "1".to_string(),
                close: "2".to_string(),
                volume: 5,
                turnover: None,
            }],
            freshness: None,
            status: FeedDataStatus::Live,
        }],
        errors: Vec::new(),
    };

    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");
    assert_eq!(detail.symbol, "AAPL");
    assert_eq!(detail.name, "Apple");
    assert_eq!(detail.snapshot, "available");
    assert_eq!(detail.snapshot_source, "OpenD");
    assert_eq!(detail.last, "210.50");
    assert_eq!(detail.change, "1.40");
    assert_eq!(detail.change_rate, "+0.67%");
    assert_eq!(detail.open, "209.00");
    assert_eq!(detail.high, "211.00");
    assert_eq!(detail.low, "208.80");
    assert_eq!(detail.prev_close, "209.10");
    assert_eq!(detail.volume, "10");
    assert_eq!(detail.turnover, "100.00");
    assert_eq!(detail.turnover_rate, "0.20");
    assert_eq!(detail.amplitude, "0.50");
    assert_eq!(detail.updated_at, "2026-06-27 10:00:00");
    assert_eq!(detail.candles.len(), 1);
    assert_eq!(detail.candles[0].period, "3m");
    assert_eq!(detail.candles[0].bars, "1");
    assert_eq!(detail.candles[0].latest_time, "2026-06-27 10:00:00");
    assert_eq!(detail.candles[0].error, "-");
    assert!(detail.errors.is_empty());
}

#[test]
fn selected_detail_model_with_missing_snapshot() {
    let security = Security::new(Market::Us, "NVDA");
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
        errors: vec![MarketDataViewError {
            scope: MarketDataViewErrorScope::Snapshot,
            message: "snapshot unavailable".to_string(),
        }],
    };

    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");
    assert_eq!(detail.snapshot, "-");
    assert_eq!(detail.name, "-");
    assert_eq!(detail.snapshot_source, "-");
    assert_eq!(detail.last, "-");
    assert_eq!(detail.updated_at, "-");
    assert!(detail
        .errors
        .contains(&"snapshot: snapshot unavailable".to_string()));
}

#[test]
fn selected_detail_model_with_candle_errors() {
    let security = Security::new(Market::Us, "MSFT");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: None,
        snapshot_source: Some(GetSnapshotSource::Cache),
        quote_display: None,
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![CandlesView {
            symbol: security,
            period: KlinePeriod::Min15,
            items: vec![],
            freshness: None,
            status: FeedDataStatus::Failed,
        }],
        errors: vec![MarketDataViewError {
            scope: MarketDataViewErrorScope::Candle(KlinePeriod::Min15),
            message: "kline failed".to_string(),
        }],
    };

    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let detail = model.selected_detail(0).expect("selected detail");
    assert_eq!(detail.candles.len(), 1);
    assert_eq!(detail.candles[0].period, "15m");
    assert_eq!(detail.candles[0].bars, "0");
    assert_eq!(detail.candles[0].status, "Failed");
    assert_eq!(detail.candles[0].latest_time, "-");
    assert_eq!(detail.candles[0].error, "kline failed");
    assert!(detail.errors.contains(&"15m: kline failed".to_string()));
}

#[test]
fn selected_detail_model_with_absent_quote_display() {
    let security = Security::new(Market::Us, "GOOG");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: Some(BasicQuote {
            security,
            name: Some("Alphabet".to_string()),
            is_suspended: false,
            cur_price: 100.0,
            last_close_price: 99.0,
            open_price: 98.0,
            high_price: 101.0,
            low_price: 97.0,
            volume: 5,
            turnover: 20.0,
            turnover_rate: 0.3,
            amplitude: 0.4,
            update_time: None,
            update_timestamp: Some(1234.0),
        }),
        snapshot_source: Some(GetSnapshotSource::Cache),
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
    assert_eq!(detail.last, "100.00");
    assert_eq!(detail.change, "-");
    assert_eq!(detail.change_rate, "-");
    assert_eq!(detail.updated_at, "1234");
}

#[test]
fn empty_watchlist_renders_empty_state_model() {
    let model = build_loaded_model(
        "Connected",
        &sample_status(),
        &WatchlistMarketDataView {
            symbol_count: 0,
            view: MarketDataView {
                results: Vec::new(),
            },
            diagnostics: WatchlistMarketDataViewDiagnostics {
                watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
                group_name: None,
                group_found: true,
                total_candidates: 0,
                deduped_symbols: 0,
            },
        },
    );

    assert!(model.rows.is_empty());
    assert!(model.details.is_empty());
    assert_eq!(model.selected_detail(0), None);
    assert_eq!(
        model.empty_message.as_deref(),
        Some("No watchlist symbols available")
    );
}
