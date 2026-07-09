#[path = "model_build.rs"]
mod model_build;
#[path = "model_format.rs"]
mod model_format;
#[path = "model_types.rs"]
mod model_types;

pub use model_build::{build_loaded_model, build_status_summary, data_state_summary};
pub use model_types::{
    apply_filter, build_group_picker, CandleDetailRow, DataState, GroupPickerItem,
    GroupPickerState, LoadedViewModel, SelectedSymbolDetail, StatusSummary, WatchlistTableRow,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        daemon::{
            BasicQuotePolicyStats, DaemonDiagnosticsStatus, DaemonStats, KlinePolicyStats,
            OrderBookPolicyStats, TickerPolicyStats, TimelinePolicyStats,
        },
        BasicQuote, CandleView, CandlesView, DaemonStatus, DataFreshness, FeedDataStatus,
        GetSnapshotSource, KlinePeriod, Market, MarketDataQuoteDisplay, MarketDataQuoteSource,
        MarketDataView, MarketDataViewEntry, MarketDataViewError, MarketDataViewErrorScope,
        RefreshStatus, Security, StartupFeedStatus, WatchlistMarketDataView,
        WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
    };

    fn sample_status() -> DaemonStatus {
        DaemonStatus {
            stats: DaemonStats::default(),
            subscriber_count: 2,
            subscription_count: 4,
            pending_unsubscribe_count: 0,
            basic_quote_policy: BasicQuotePolicyStats::default(),
            order_book_policy: OrderBookPolicyStats::default(),
            ticker_policy: TickerPolicyStats::default(),
            kline_policy: KlinePolicyStats::default(),
            timeline_policy: TimelinePolicyStats::default(),
            startup_feed: StartupFeedStatus::Success(crate::StartupFeedAcquisitionResult {
                total_candidates: 2,
                watchlist_candidates: 2,
                restored_candidates: 0,
                open: 2,
                closed: 0,
                unknown: 0,
                fallback: 0,
                subscribed: 2,
                skipped: 0,
                decisions: Vec::new(),
            }),
            diagnostics: DaemonDiagnosticsStatus {
                startup_feed_force_fail: false,
            },
            last_refresh: RefreshStatus::NotRun,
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
        assert_eq!(row.symbol, "US.AAPL");
        assert_eq!(row.last, "210.50");
        assert_eq!(row.change, "1.40");
        assert_eq!(row.change_rate, "0.67%");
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
        assert_eq!(detail.symbol, "US.AAPL");
        assert_eq!(detail.name, "Apple");
        assert_eq!(detail.snapshot, "available");
        assert_eq!(detail.snapshot_source, "OpenD");
        assert_eq!(detail.last, "210.50");
        assert_eq!(detail.change, "1.40");
        assert_eq!(detail.change_rate, "0.67%");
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
}
