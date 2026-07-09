use super::{model_test_fixtures::*, *};
use crate::{
    BasicQuote, Market, MarketDataView, MarketDataViewEntry, Security, WatchlistMarketDataView,
    WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
};

#[test]
fn group_picker_metadata_unavailable_shows_diagnostic() {
    use crate::{WatchlistGroupsDiagnostics, WatchlistGroupsSource, WatchlistGroupsView};
    let view = WatchlistGroupsView {
        groups: Vec::new(),
        diagnostics: WatchlistGroupsDiagnostics {
            source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: 0,
            total_symbols: 0,
            deduped_symbols: 0,
            group_metadata_available: false,
        },
    };
    let picker = build_group_picker(Some(&view), None);
    assert_eq!(picker.items.len(), 1);
    assert!(picker.items[0].is_all);
    assert_eq!(
        picker.last_error.as_deref(),
        Some("Group metadata unavailable")
    );

    // Combined with existing error
    let picker2 = build_group_picker(Some(&view), Some("IPC failed"));
    assert_eq!(
        picker2.last_error.as_deref(),
        Some("IPC failed; Group metadata unavailable")
    );
}

#[test]
fn group_picker_empty_metadata_available_no_error() {
    use crate::{WatchlistGroupsDiagnostics, WatchlistGroupsSource, WatchlistGroupsView};
    let view = WatchlistGroupsView {
        groups: Vec::new(),
        diagnostics: WatchlistGroupsDiagnostics {
            source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: 0,
            total_symbols: 0,
            deduped_symbols: 0,
            group_metadata_available: true,
        },
    };
    let picker = build_group_picker(Some(&view), None);
    assert_eq!(picker.items.len(), 1);
    assert!(picker.items[0].is_all);
    assert!(picker.last_error.is_none());
}

#[test]
fn apply_filter_empty_query_returns_all() {
    let security = Security::new(Market::Us, "AAPL");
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
        candles: vec![],
        errors: vec![],
    };
    let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
    let (rows, details) = apply_filter(&model.rows, &model.details, "");
    assert_eq!(rows.len(), 1);
    assert_eq!(details.len(), 1);
}

#[test]
fn apply_filter_case_insensitive_matches_symbol() {
    let security = Security::new(Market::Us, "AAPL");
    let entry = MarketDataViewEntry {
        security: security.clone(),
        snapshot: Some(BasicQuote {
            security,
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

    // Lowercase match
    let (rows, _) = apply_filter(&model.rows, &model.details, "aapl");
    assert_eq!(rows.len(), 1);

    // Uppercase match
    let (rows, _) = apply_filter(&model.rows, &model.details, "AAPL");
    assert_eq!(rows.len(), 1);

    // Partial match
    let (rows, _) = apply_filter(&model.rows, &model.details, "apl");
    assert_eq!(rows.len(), 1);

    // Name match
    let (rows, _) = apply_filter(&model.rows, &model.details, "apple");
    assert_eq!(rows.len(), 1);

    // No match
    let (rows, _) = apply_filter(&model.rows, &model.details, "ZZZZ");
    assert_eq!(rows.len(), 0);
}

#[test]
fn apply_filter_preserves_order() {
    let s1 = Security::new(Market::Us, "AAPL");
    let s2 = Security::new(Market::Us, "NVDA");
    let entry1 = MarketDataViewEntry {
        security: s1,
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
    let entry2 = MarketDataViewEntry {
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
        errors: vec![],
    };
    let watchlist = WatchlistMarketDataView {
        symbol_count: 2,
        view: MarketDataView {
            results: vec![entry1, entry2],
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

    let (rows, _) = apply_filter(&model.rows, &model.details, "aapl");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].symbol, "US.AAPL");

    let (rows, _) = apply_filter(&model.rows, &model.details, "nvda");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].symbol, "US.NVDA");
}
