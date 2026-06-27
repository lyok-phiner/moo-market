use crate::{
    DaemonStatus, FeedDataStatus, GetSnapshotSource, KlinePeriod, Market, MarketDataFallbackSource,
    MarketDataQuoteSource, MarketDataViewEntry, MarketDataViewError, MarketDataViewErrorScope,
    RefreshStatus, StartupFeedStatus, WatchlistGroupsView, WatchlistMarketDataView,
};

/// Apply a case-insensitive substring filter to loaded watchlist rows and details.
/// Returns filtered vectors preserving original order.
pub fn apply_filter(
    rows: &[WatchlistTableRow],
    details: &[SelectedSymbolDetail],
    query: &str,
) -> (Vec<WatchlistTableRow>, Vec<SelectedSymbolDetail>) {
    if query.is_empty() {
        return (rows.to_vec(), details.to_vec());
    }
    let lower = query.to_lowercase();
    let filtered: Vec<_> = rows
        .iter()
        .zip(details.iter())
        .filter(|(row, detail)| {
            let symbol_match = row.symbol.to_lowercase().contains(&lower);
            let name_match = detail.name.to_lowercase().contains(&lower);
            symbol_match || name_match
        })
        .map(|(row, detail)| (row.clone(), detail.clone()))
        .collect();
    let filtered_rows = filtered.iter().map(|(r, _)| r.clone()).collect();
    let filtered_details = filtered.iter().map(|(_, d)| d.clone()).collect();
    (filtered_rows, filtered_details)
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataState {
    Ok,
    Partial,
    Empty,
    Error,
}

impl DataState {
    pub fn as_str(self) -> &'static str {
        match self {
            DataState::Ok => "ok",
            DataState::Partial => "partial",
            DataState::Empty => "empty",
            DataState::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandleDetailRow {
    pub period: String,
    pub bars: String,
    pub status: String,
    pub latest_time: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSymbolDetail {
    pub symbol: String,
    pub name: String,
    pub snapshot: String,
    pub snapshot_source: String,
    pub last: String,
    pub change: String,
    pub change_rate: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub prev_close: String,
    pub volume: String,
    pub turnover: String,
    pub turnover_rate: String,
    pub amplitude: String,
    pub updated_at: String,
    pub candles: Vec<CandleDetailRow>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPickerItem {
    pub label: String,
    pub group_name: Option<String>,
    pub is_all: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPickerState {
    pub items: Vec<GroupPickerItem>,
    pub selected_index: usize,
    pub open: bool,
    pub last_error: Option<String>,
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
    pub details: Vec<SelectedSymbolDetail>,
    pub status: StatusSummary,
    pub data_state: DataState,
    pub empty_message: Option<String>,
}

impl LoadedViewModel {
    pub fn selected_detail(&self, index: usize) -> Option<&SelectedSymbolDetail> {
        self.details.get(index)
    }
}

pub fn build_group_picker(
    groups_view: Option<&WatchlistGroupsView>,
    error: Option<&str>,
) -> GroupPickerState {
    let mut items = Vec::new();

    // First item is always the TUI alias "All"
    items.push(GroupPickerItem {
        label: "All".to_string(),
        group_name: None,
        is_all: true,
    });

    let mut last_error = error.map(|s| s.to_string());

    if let Some(view) = groups_view {
        // Check for metadata-unavailable diagnostic
        if !view.diagnostics.group_metadata_available {
            let warning = "Group metadata unavailable".to_string();
            last_error = Some(match last_error {
                Some(existing) => format!("{existing}; {warning}"),
                None => warning,
            });
        }

        for group in &view.groups {
            items.push(GroupPickerItem {
                label: format!("{} ({})", group.name, group.symbol_count),
                group_name: Some(group.name.clone()),
                is_all: false,
            });
        }
    }

    GroupPickerState {
        items,
        selected_index: 0,
        open: false,
        last_error,
    }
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
    let details = watchlist
        .view
        .results
        .iter()
        .map(build_detail)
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
        details,
        status: build_status_summary(connection_label, status),
        data_state: data_state_summary(watchlist),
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
        snapshot_source: source_label(entry),
        min3: candle_cell(entry, KlinePeriod::Min3),
        min15: candle_cell(entry, KlinePeriod::Min15),
        min60: candle_cell(entry, KlinePeriod::Min60),
        errors: error_summary(entry),
    }
}

fn build_detail(entry: &MarketDataViewEntry) -> SelectedSymbolDetail {
    let symbol = format_symbol(&entry.security.market, &entry.security.code);
    let errors = error_lines(entry);

    SelectedSymbolDetail {
        symbol,
        name: entry
            .snapshot
            .as_ref()
            .and_then(|quote| quote.name.clone())
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.name.clone())
            })
            .unwrap_or_else(|| "-".to_string()),
        snapshot: if entry.snapshot.is_some() {
            "available".to_string()
        } else {
            "-".to_string()
        },
        snapshot_source: source_label(entry),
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
        open: entry
            .snapshot
            .as_ref()
            .map(|quote| format_price(quote.open_price))
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.open_price.map(format_price))
            })
            .unwrap_or_else(|| "-".to_string()),
        high: entry
            .snapshot
            .as_ref()
            .map(|quote| format_price(quote.high_price))
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.high_price.map(format_price))
            })
            .unwrap_or_else(|| "-".to_string()),
        low: entry
            .snapshot
            .as_ref()
            .map(|quote| format_price(quote.low_price))
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.low_price.map(format_price))
            })
            .unwrap_or_else(|| "-".to_string()),
        prev_close: entry
            .snapshot
            .as_ref()
            .map(|quote| format_price(quote.last_close_price))
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.prev_close_price.map(format_price))
            })
            .unwrap_or_else(|| "-".to_string()),
        volume: entry
            .snapshot
            .as_ref()
            .map(|quote| quote.volume.to_string())
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.volume.map(|value| format!("{value:.0}")))
            })
            .unwrap_or_else(|| "-".to_string()),
        turnover: entry
            .snapshot
            .as_ref()
            .map(|quote| format_price(quote.turnover))
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.turnover.map(format_price))
            })
            .unwrap_or_else(|| "-".to_string()),
        turnover_rate: entry
            .snapshot
            .as_ref()
            .map(|quote| format_price(quote.turnover_rate))
            .unwrap_or_else(|| "-".to_string()),
        amplitude: entry
            .snapshot
            .as_ref()
            .map(|quote| format_price(quote.amplitude))
            .unwrap_or_else(|| "-".to_string()),
        updated_at: entry
            .quote_time
            .clone()
            .or_else(|| {
                entry.snapshot.as_ref().and_then(|quote| {
                    quote
                        .update_time
                        .clone()
                        .or_else(|| quote.update_timestamp.map(format_timestamp))
                })
            })
            .or_else(|| {
                entry
                    .market_snapshot
                    .as_ref()
                    .and_then(|quote| quote.update_time.clone())
            })
            .unwrap_or_else(|| "-".to_string()),
        candles: entry
            .candles
            .iter()
            .map(|view| build_candle_detail(view, &entry.errors))
            .collect(),
        errors,
    }
}

fn build_candle_detail(
    view: &crate::CandlesView,
    errors: &[MarketDataViewError],
) -> CandleDetailRow {
    CandleDetailRow {
        period: view.period.to_string(),
        bars: view.items.len().to_string(),
        status: format!("{:?}", view.status),
        latest_time: view
            .items
            .last()
            .map(|item| item.time.clone())
            .unwrap_or_else(|| "-".to_string()),
        error: errors_for_period(errors, view.period),
    }
}

fn source_label(entry: &MarketDataViewEntry) -> String {
    match entry.fallback_source {
        Some(MarketDataFallbackSource::PreviousTradingDayHistory) => match &entry.fallback_time {
            Some(time) => format!("PrevDay {time}"),
            None => "PrevDay".to_string(),
        },
        None => match entry.quote_source {
            Some(MarketDataQuoteSource::MarketSnapshot) => "Snapshot".to_string(),
            Some(MarketDataQuoteSource::BasicQuote) => "BasicQot".to_string(),
            None => match entry.snapshot_source {
                Some(GetSnapshotSource::Cache) => "Cache".to_string(),
                Some(GetSnapshotSource::OpenD) => "OpenD".to_string(),
                None => "-".to_string(),
            },
        },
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

fn format_timestamp(timestamp: f64) -> String {
    if !timestamp.is_finite() {
        return "-".to_string();
    }
    if timestamp.fract() == 0.0 {
        format!("{timestamp:.0}")
    } else {
        format!("{timestamp:.3}")
    }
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

fn errors_for_period(errors: &[MarketDataViewError], period: KlinePeriod) -> String {
    let matching = errors
        .iter()
        .filter_map(|error| match error.scope {
            MarketDataViewErrorScope::Candle(error_period) if error_period == period => {
                Some(error.message.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if matching.is_empty() {
        "-".to_string()
    } else {
        matching.join(" | ")
    }
}

fn error_summary(entry: &MarketDataViewEntry) -> String {
    if entry.errors.is_empty() {
        return "-".to_string();
    }

    let has_quote = has_usable_quote(entry);
    let has_candles = has_usable_candles(entry);
    let has_snapshot_error = entry
        .errors
        .iter()
        .any(|error| matches!(error.scope, MarketDataViewErrorScope::Snapshot));
    let has_not_requested_candle = entry.errors.iter().any(|error| {
        matches!(error.scope, MarketDataViewErrorScope::Candle(_))
            && error.message.contains("NotRequested")
    }) || entry
        .candles
        .iter()
        .any(|view| matches!(view.status, FeedDataStatus::NotRequested));

    if !has_quote && !has_candles && has_snapshot_error && has_not_requested_candle {
        return "No market data".to_string();
    }
    if !has_quote && has_snapshot_error {
        return "No quote".to_string();
    }
    if has_not_requested_candle {
        return "Candles not requested".to_string();
    }
    if has_quote || has_candles {
        return "Partial".to_string();
    }

    "Error".to_string()
}

pub fn data_state_summary(watchlist: &WatchlistMarketDataView) -> DataState {
    if watchlist.symbol_count == 0 || watchlist.view.results.is_empty() {
        return DataState::Empty;
    }

    let usable_count = watchlist
        .view
        .results
        .iter()
        .filter(|entry| has_usable_quote(entry) || has_usable_candles(entry))
        .count();
    let error_count = watchlist
        .view
        .results
        .iter()
        .filter(|entry| !entry.errors.is_empty())
        .count();

    match (usable_count, error_count) {
        (0, _) => DataState::Empty,
        (_, 0) if usable_count == watchlist.view.results.len() => DataState::Ok,
        _ => DataState::Partial,
    }
}

fn has_usable_quote(entry: &MarketDataViewEntry) -> bool {
    entry
        .quote_display
        .as_ref()
        .and_then(|quote| quote.last.as_ref())
        .is_some()
        || entry.snapshot.is_some()
}

fn has_usable_candles(entry: &MarketDataViewEntry) -> bool {
    entry.candles.iter().any(|view| !view.items.is_empty())
}

fn error_lines(entry: &MarketDataViewEntry) -> Vec<String> {
    let mut lines = entry
        .errors
        .iter()
        .map(|error| match error.scope {
            MarketDataViewErrorScope::Snapshot => format!("snapshot: {}", error.message),
            MarketDataViewErrorScope::Candle(period) => format!("{period}: {}", error.message),
        })
        .collect::<Vec<_>>();
    if let Some(time) = &entry.quote_time {
        lines.push(format!("quote_time={time}"));
    }
    if let Some(time) = &entry.fallback_time {
        lines.push(format!("fallback_time={time}"));
    }
    if let Some(reason) = &entry.fallback_reason {
        lines.push(format!("fallback: {reason}"));
    }
    lines
}

fn startup_feed_summary(status: &StartupFeedStatus) -> String {
    match status {
        StartupFeedStatus::NotRun => "NotRun".to_string(),
        StartupFeedStatus::Success(result) => format!("subscribed {}", result.subscribed),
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
    fn row_displays_daemon_provided_previous_day_fallback_source() {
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
        assert_eq!(row.snapshot_source, "PrevDay 2026-06-26 16:00:00");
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
