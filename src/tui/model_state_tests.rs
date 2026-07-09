use super::{model_test_fixtures::*, *};
use crate::{
    BasicQuote, CandlesView, FeedDataStatus, GetSnapshotSource, KlinePeriod, Market,
    MarketDataView, MarketDataViewEntry, MarketDataViewError, MarketDataViewErrorScope, Security,
    WatchlistMarketDataView, WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
};

#[test]
fn data_state_empty_for_symbols_with_no_quote_or_candles() {
    let security = Security::new(Market::Us, "AAPL");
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
        candles: vec![CandlesView {
            symbol: Security::new(Market::Us, "AAPL"),
            period: KlinePeriod::Min3,
            items: vec![],
            freshness: None,
            status: FeedDataStatus::NotRequested,
        }],
        errors: vec![
            MarketDataViewError {
                scope: MarketDataViewErrorScope::Snapshot,
                message: "snapshot returned empty quote".to_string(),
            },
            MarketDataViewError {
                scope: MarketDataViewErrorScope::Candle(KlinePeriod::Min3),
                message: "candle fetch failed: NotRequested".to_string(),
            },
        ],
    };
    let watchlist = sample_watchlist(entry);
    let model = build_loaded_model("Connected", &sample_status(), &watchlist);
    assert_eq!(model.data_state, DataState::Empty);
    assert_eq!(model.rows[0].errors, "No market data");
    assert!(model.details[0]
        .errors
        .contains(&"snapshot: snapshot returned empty quote".to_string()));
}

#[test]
fn data_state_partial_for_mixed_data_and_errors() {
    let s1 = Security::new(Market::Us, "AAPL");
    let s2 = Security::new(Market::Us, "NVDA");
    let with_data = MarketDataViewEntry {
        security: s1.clone(),
        snapshot: Some(BasicQuote {
            security: s1,
            name: Some("Apple".to_string()),
            is_suspended: false,
            cur_price: 100.0,
            last_close_price: 99.0,
            open_price: 99.0,
            high_price: 101.0,
            low_price: 98.0,
            volume: 10,
            turnover: 10.0,
            turnover_rate: 0.1,
            amplitude: 0.2,
            update_time: None,
            update_timestamp: None,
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
    let error_only = MarketDataViewEntry {
        security: s2,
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
    let watchlist = WatchlistMarketDataView {
        symbol_count: 2,
        view: MarketDataView {
            results: vec![with_data, error_only],
        },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: None,
            group_found: true,
            total_candidates: 2,
            deduped_symbols: 2,
        },
    };
    let model = build_loaded_model("Connected", &sample_status(), &watchlist);
    assert_eq!(model.data_state, DataState::Partial);
    assert_eq!(model.rows[1].errors, "No quote");
}

#[test]
fn candle_not_requested_error_uses_concise_label() {
    let security = Security::new(Market::Us, "MSFT");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: Some(BasicQuote {
            security,
            name: Some("Microsoft".to_string()),
            is_suspended: false,
            cur_price: 100.0,
            last_close_price: 99.0,
            open_price: 99.0,
            high_price: 101.0,
            low_price: 98.0,
            volume: 10,
            turnover: 10.0,
            turnover_rate: 0.1,
            amplitude: 0.2,
            update_time: None,
            update_timestamp: None,
        }),
        snapshot_source: Some(GetSnapshotSource::Cache),
        quote_display: None,
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![CandlesView {
            symbol: Security::new(Market::Us, "MSFT"),
            period: KlinePeriod::Min3,
            items: vec![],
            freshness: None,
            status: FeedDataStatus::NotRequested,
        }],
        errors: vec![MarketDataViewError {
            scope: MarketDataViewErrorScope::Candle(KlinePeriod::Min3),
            message: "candle fetch failed: NotRequested".to_string(),
        }],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    assert_eq!(model.rows[0].errors, "Candles not requested");
    assert!(model.details[0]
        .errors
        .contains(&"3m: candle fetch failed: NotRequested".to_string()));
}
