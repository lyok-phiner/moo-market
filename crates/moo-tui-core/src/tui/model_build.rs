use moo::{KlinePeriod, MarketDataViewEntry, MarketDataViewError, WatchlistMarketDataView};
use moo_daemon_models::{DaemonStatus, RefreshStatus, StartupFeedStatus};

use super::{
    model_format::{
        candle_cell, error_lines, error_summary, errors_for_period, format_display_price,
        format_percent, format_price, format_symbol, format_timestamp, has_usable_candles,
        has_usable_quote, source_label,
    },
    CandleDetailRow, DataState, LiveRowState, LoadedViewModel, SelectedSymbolDetail, StatusSummary,
    WatchlistTableRow,
};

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
        membership_generation: None,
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
        rolling_3m_pct: None,
        security: entry.security.clone(),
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
        live_state: LiveRowState::Pending,
    }
}

fn build_detail(entry: &MarketDataViewEntry) -> SelectedSymbolDetail {
    let symbol = format_symbol(&entry.security.market, &entry.security.code);
    let errors = error_lines(entry);

    SelectedSymbolDetail {
        security: entry.security.clone(),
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

fn build_candle_detail(view: &moo::CandlesView, errors: &[MarketDataViewError]) -> CandleDetailRow {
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
