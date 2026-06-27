use crate::{
    DaemonStatus, FeedDataStatus, GetSnapshotSource, KlinePeriod, Market, MarketDataViewEntry,
    MarketDataViewErrorScope, RefreshStatus, StartupFeedStatus, WatchlistMarketDataView,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchlistTableRow {
    pub symbol: String,
    pub last: String,
    pub change: String,
    pub change_rate: String,
    pub snapshot_source: String,
    pub min3: String,
    pub min15: String,
    pub min60: String,
    pub errors: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSummary {
    pub connection: String,
    pub subscription_count: String,
    pub subscriber_count: String,
    pub startup_feed: String,
    pub last_refresh: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedViewModel {
    pub rows: Vec<WatchlistTableRow>,
    pub status: StatusSummary,
    pub empty_message: Option<String>,
}

pub fn build_loaded_model(
    connection_label: &str,
    status: &DaemonStatus,
    watchlist: &WatchlistMarketDataView,
) -> LoadedViewModel {
    let rows = watchlist
        .view
        .results
        .iter()
        .map(build_row)
        .collect::<Vec<_>>();

    let empty_message = if watchlist.symbol_count == 0 {
        if !watchlist.diagnostics.group_found {
            Some(match &watchlist.diagnostics.group_name {
                Some(group) => format!("Watchlist group not found: {group}"),
                None => "Watchlist group not found".to_string(),
            })
        } else {
            Some("No watchlist symbols available".to_string())
        }
    } else {
        None
    };

    LoadedViewModel {
        rows,
        status: build_status_summary(connection_label, status),
        empty_message,
    }
}

pub fn build_status_summary(connection_label: &str, status: &DaemonStatus) -> StatusSummary {
    StatusSummary {
        connection: connection_label.to_string(),
        subscription_count: status.subscription_count.to_string(),
        subscriber_count: status.subscriber_count.to_string(),
        startup_feed: startup_feed_summary(&status.startup_feed),
        last_refresh: refresh_summary(&status.last_refresh),
    }
}

fn build_row(entry: &MarketDataViewEntry) -> WatchlistTableRow {
    WatchlistTableRow {
        symbol: format_symbol(&entry.security.market, &entry.security.code),
        last: entry
            .quote_display
            .as_ref()
            .and_then(|quote| quote.last.as_ref().map(|value| format_display_price(value)))
            .or_else(|| {
                entry
                    .snapshot
                    .as_ref()
                    .map(|quote| format_price(quote.cur_price))
            })
            .unwrap_or_else(|| "-".to_string()),
        change: entry
            .quote_display
            .as_ref()
            .and_then(|quote| {
                quote
                    .change
                    .as_ref()
                    .map(|value| format_display_price(value))
            })
            .unwrap_or_else(|| "-".to_string()),
        change_rate: entry
            .quote_display
            .as_ref()
            .and_then(|quote| {
                quote
                    .change_rate
                    .as_ref()
                    .map(|value| format_percent(value))
            })
            .unwrap_or_else(|| "-".to_string()),
        snapshot_source: match entry.snapshot_source {
            Some(GetSnapshotSource::Cache) => "Cache".to_string(),
            Some(GetSnapshotSource::OpenD) => "OpenD".to_string(),
            None => "-".to_string(),
        },
        min3: candle_cell(entry, KlinePeriod::Min3),
        min15: candle_cell(entry, KlinePeriod::Min15),
        min60: candle_cell(entry, KlinePeriod::Min60),
        errors: error_summary(entry),
    }
}

fn format_symbol(market: &Market, code: &str) -> String {
    let market = match market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(value) => value,
    };
    format!("{market}.{code}")
}

fn format_price(price: f64) -> String {
    if price.is_finite() {
        format!("{price:.2}")
    } else {
        "-".to_string()
    }
}

fn format_display_price(value: &str) -> String {
    value
        .parse::<f64>()
        .ok()
        .map(format_price)
        .unwrap_or_else(|| "-".to_string())
}

fn format_percent(value: &str) -> String {
    value
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:.2}%"))
        .unwrap_or_else(|| "-".to_string())
}

fn candle_cell(entry: &MarketDataViewEntry, period: KlinePeriod) -> String {
    match entry.candles.iter().find(|c| c.period == period) {
        Some(view) => match view.status {
            FeedDataStatus::Failed => "err".to_string(),
            _ => view.items.len().to_string(),
        },
        None => "-".to_string(),
    }
}

fn error_summary(entry: &MarketDataViewEntry) -> String {
    if entry.errors.is_empty() {
        return "-".to_string();
    }

    entry
        .errors
        .iter()
        .map(|error| match error.scope {
            MarketDataViewErrorScope::Snapshot => format!("snapshot: {}", error.message),
            MarketDataViewErrorScope::Candle(period) => format!("{period}: {}", error.message),
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn startup_feed_summary(status: &StartupFeedStatus) -> String {
    match status {
        StartupFeedStatus::NotRun => "NotRun".to_string(),
        StartupFeedStatus::Success(result) => format!("Success(subscribed={})", result.subscribed),
        StartupFeedStatus::Failed(failure) => format!("Failed({:?})", failure.kind),
    }
}

fn refresh_summary(status: &RefreshStatus) -> String {
    match status {
        RefreshStatus::NotRun => "NotRun".to_string(),
        RefreshStatus::Success(result) => {
            format!("Success(total={})", result.gating.total_candidates)
        }
        RefreshStatus::Failed(failure) => format!("Failed({:?})", failure.kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        daemon::{
            BasicQuotePolicyStats, DaemonDiagnosticsStatus, DaemonStats, KlinePolicyStats,
            OrderBookPolicyStats, TickerPolicyStats, TimelinePolicyStats,
        },
        BasicQuote, CandleView, CandlesView, DataFreshness, FeedDataStatus, MarketDataQuoteDisplay,
        MarketDataView, MarketDataViewEntry, MarketDataViewError, Security,
        WatchlistMarketDataView, WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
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
        assert_eq!(
            model.empty_message.as_deref(),
            Some("No watchlist symbols available")
        );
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
        assert!(row.errors.contains("snapshot: snapshot unavailable"));
        assert!(row.errors.contains("3m: kline failed"));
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
            candles: vec![],
            errors: vec![],
        };

        let model = build_loaded_model("Connected", &sample_status(), &sample_watchlist(entry));
        let row = &model.rows[0];
        assert_eq!(row.last, "100.00");
        assert_eq!(row.change, "100.00");
        assert_eq!(row.change_rate, "-");
    }
}
