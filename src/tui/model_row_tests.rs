use super::{model_test_fixtures::*, *};
use crate::{
    BasicQuote, CandlesView, FeedDataStatus, GetSnapshotSource, KlinePeriod, Market,
    MarketDataQuoteDisplay, MarketDataQuoteSource, MarketDataViewEntry, MarketDataViewError,
    MarketDataViewErrorScope, Security,
};

#[test]
fn row_does_not_display_previous_day_fallback_as_latest_source() {
    let security = Security::new(Market::Us, "AAPL");
    let entry = MarketDataViewEntry {
        security,
        snapshot: None,
        snapshot_source: None,
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("123.450000".to_string()),
            change: None,
            change_rate: None,
        }),
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: Some(crate::MarketDataFallbackSource::PreviousTradingDayHistory),
        fallback_reason: Some(
            "fallback=previous_trading_day fallback_reason=market_closed_snapshot_empty"
                .to_string(),
        ),
        fallback_time: Some("2026-06-26 16:00:00".to_string()),
        candles: vec![],
        errors: vec![MarketDataViewError {
            scope: MarketDataViewErrorScope::Snapshot,
            message: "previous trading day fallback: close only".to_string(),
        }],
    };

    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let row = &model.rows[0];
    assert_eq!(row.last, "123.45");
    assert_eq!(row.change, "-");
    assert_eq!(row.change_rate, "-");
    assert_ne!(row.snapshot_source, "PrevDay 2026-06-26 16:00:00");
    assert_eq!(row.snapshot_source, "-");
    assert!(model.details[0]
        .errors
        .contains(&"fallback_time=2026-06-26 16:00:00".to_string()));
    assert!(model.details[0]
        .errors
        .iter()
        .any(|line| line.contains("fallback=previous_trading_day")));
}

#[test]
fn row_displays_daemon_provided_market_snapshot_source_and_quote_time() {
    let security = Security::new(Market::Us, "AAPL");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: None,
        snapshot_source: Some(GetSnapshotSource::OpenD),
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("123.450000".to_string()),
            change: Some("3.450000".to_string()),
            change_rate: Some("2.875000".to_string()),
        }),
        quote_source: Some(MarketDataQuoteSource::MarketSnapshot),
        quote_time: Some("2026-06-26 16:00:00".to_string()),
        market_snapshot: Some(crate::MarketSnapshotQuote {
            security,
            name: Some("Apple".to_string()),
            update_time: Some("2026-06-26 16:00:00".to_string()),
            last_price: Some(123.45),
            open_price: Some(120.0),
            high_price: Some(124.0),
            low_price: Some(119.0),
            prev_close_price: Some(120.0),
            volume: Some(12345.0),
            turnover: Some(45678.0),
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
    let row = &model.rows[0];
    assert_eq!(row.snapshot_source, "Snapshot");
    assert_eq!(row.last, "123.45");
    assert_eq!(row.change, "3.45");
    assert_eq!(row.change_rate, "2.88%");
    let detail = &model.details[0];
    assert_eq!(detail.updated_at, "2026-06-26 16:00:00");
    assert_eq!(detail.name, "Apple");
    assert!(detail
        .errors
        .contains(&"quote_time=2026-06-26 16:00:00".to_string()));
}

#[test]
fn row_uses_backend_quote_display_and_formats_change_rate() {
    let security = Security::new(Market::Us, "MSFT");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: Some(BasicQuote {
            security,
            name: Some("Microsoft".to_string()),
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
            update_time: Some("2026-06-27 10:00:00".to_string()),
            update_timestamp: Some(1.0),
        }),
        snapshot_source: Some(GetSnapshotSource::Cache),
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("300.000000".to_string()),
            change: Some("5.000000".to_string()),
            change_rate: Some("1.694915".to_string()),
        }),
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
    let row = &model.rows[0];
    assert_eq!(row.last, "300.00");
    assert_eq!(row.change, "5.00");
    assert_eq!(row.change_rate, "1.69%");
    assert_eq!(row.snapshot_source, "Cache");
}

#[test]
fn partial_errors_render_row_error_summary() {
    let security = Security::new(Market::Us, "NVDA");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: None,
        snapshot_source: None,
        quote_display: None,
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![CandlesView {
            symbol: security,
            period: KlinePeriod::Min3,
            items: Vec::new(),
            freshness: None,
            status: FeedDataStatus::Failed,
        }],
        errors: vec![
            MarketDataViewError {
                scope: MarketDataViewErrorScope::Snapshot,
                message: "snapshot unavailable".to_string(),
            },
            MarketDataViewError {
                scope: MarketDataViewErrorScope::Candle(KlinePeriod::Min3),
                message: "kline failed".to_string(),
            },
        ],
    };

    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let row = &model.rows[0];
    assert_eq!(row.last, "-");
    assert_eq!(row.change, "-");
    assert_eq!(row.change_rate, "-");
    assert_eq!(row.min3, "err");
    assert_eq!(row.errors, "No quote");
    assert!(model.details[0]
        .errors
        .contains(&"snapshot: snapshot unavailable".to_string()));
    assert!(model.details[0]
        .errors
        .contains(&"3m: kline failed".to_string()));
}

#[test]
fn change_rate_is_dash_when_missing_in_quote_display() {
    let security = Security::new(Market::Us, "GOOG");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: Some(BasicQuote {
            security,
            name: Some("Alphabet".to_string()),
            is_suspended: false,
            cur_price: 100.0,
            last_close_price: 0.0,
            open_price: 0.0,
            high_price: 0.0,
            low_price: 0.0,
            volume: 0,
            turnover: 0.0,
            turnover_rate: 0.0,
            amplitude: 0.0,
            update_time: None,
            update_timestamp: None,
        }),
        snapshot_source: Some(GetSnapshotSource::Cache),
        quote_display: Some(MarketDataQuoteDisplay {
            last: Some("100.000000".to_string()),
            change: Some("100.000000".to_string()),
            change_rate: None,
        }),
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
    let row = &model.rows[0];
    assert_eq!(row.last, "100.00");
    assert_eq!(row.change, "100.00");
    assert_eq!(row.change_rate, "-");
}
