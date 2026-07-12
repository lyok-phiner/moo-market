use crate::{
    daemon::{
        BasicQuotePolicyStats, DaemonDiagnosticsStatus, DaemonStats, KlinePolicyStats,
        OrderBookPolicyStats, TickerPolicyStats, TimelinePolicyStats,
    },
    BasicQuote, CandlesView, DaemonStatus, FeedDataStatus, GetSnapshotSource, Market,
    MarketDataQuoteDisplay, MarketDataView, MarketDataViewEntry, MarketDataViewError,
    MarketDataViewErrorScope, RefreshStatus, Security, StartupFeedAcquisitionResult,
    StartupFeedStatus, SymbolDisplay, WatchlistGroupSummary, WatchlistGroupView,
    WatchlistGroupsDiagnostics, WatchlistGroupsSource, WatchlistGroupsView, WatchlistLoadStatus,
    WatchlistMarketDataView, WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
    WatchlistSource, WatchlistSymbolView, WatchlistView,
};

pub(super) fn empty_secondary_feed(symbol: &str) -> super::super::model::TuiSecondaryFeedDetail {
    super::super::model::TuiSecondaryFeedDetail {
        symbol: symbol.to_string(),
        order_book_bids: 0,
        order_book_asks: 0,
        order_book_status: "available".to_string(),
        ticker_items: 0,
        ticker_status: "available".to_string(),
        timeline_items: 0,
        timeline_status: "available".to_string(),
    }
}

pub(super) fn sample_status(subscription_count: usize, subscriber_count: usize) -> DaemonStatus {
    DaemonStatus {
        stats: DaemonStats::default(),
        subscriber_count,
        subscription_count,
        pending_unsubscribe_count: 0,
        basic_quote_policy: BasicQuotePolicyStats::default(),
        order_book_policy: OrderBookPolicyStats::default(),
        ticker_policy: TickerPolicyStats::default(),
        kline_policy: KlinePolicyStats::default(),
        timeline_policy: TimelinePolicyStats::default(),
        startup_feed: StartupFeedStatus::Success(StartupFeedAcquisitionResult {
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
            core_symbols: Vec::new(),
            watchlist_group_configured: false,
        },
        last_refresh: RefreshStatus::NotRun,
    }
}

pub(super) fn sample_groups_view() -> WatchlistGroupsView {
    WatchlistGroupsView {
        groups: vec![
            WatchlistGroupSummary {
                name: "Tech".to_string(),
                symbol_count: 2,
            },
            WatchlistGroupSummary {
                name: "AI".to_string(),
                symbol_count: 1,
            },
        ],
        diagnostics: WatchlistGroupsDiagnostics {
            source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: 2,
            total_symbols: 2,
            deduped_symbols: 2,
            group_metadata_available: true,
        },
    }
}

pub(super) fn sample_watchlist(
    symbols: &[&str],
    group_name: Option<&str>,
    group_found: bool,
) -> WatchlistMarketDataView {
    let results = symbols
        .iter()
        .map(|code| {
            let security = Security::new(Market::Us, *code);
            MarketDataViewEntry {
                security: security.clone(),
                snapshot: Some(BasicQuote {
                    security: security.clone(),
                    name: Some((*code).to_string()),
                    is_suspended: false,
                    cur_price: 100.0,
                    last_close_price: 99.0,
                    open_price: 99.5,
                    high_price: 100.5,
                    low_price: 98.5,
                    volume: 10,
                    turnover: 1000.0,
                    turnover_rate: 0.1,
                    amplitude: 0.2,
                    update_time: Some("2026-06-27 12:00:00".to_string()),
                    update_timestamp: Some(1.0),
                }),
                snapshot_source: Some(GetSnapshotSource::OpenD),
                quote_display: Some(MarketDataQuoteDisplay {
                    last: Some("100.000000".to_string()),
                    change: Some("1.000000".to_string()),
                    change_rate: Some("1.010101".to_string()),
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
                        period: crate::KlinePeriod::Min3,
                        items: Vec::new(),
                        freshness: None,
                        status: FeedDataStatus::SubscribedNoData,
                    },
                    CandlesView {
                        symbol: security.clone(),
                        period: crate::KlinePeriod::Min15,
                        items: Vec::new(),
                        freshness: None,
                        status: FeedDataStatus::SubscribedNoData,
                    },
                    CandlesView {
                        symbol: security,
                        period: crate::KlinePeriod::Min60,
                        items: Vec::new(),
                        freshness: None,
                        status: FeedDataStatus::SubscribedNoData,
                    },
                ],
                errors: Vec::new(),
            }
        })
        .collect();

    WatchlistMarketDataView {
        symbol_count: symbols.len(),
        view: MarketDataView { results },
        diagnostics: WatchlistMarketDataViewDiagnostics {
            watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
            group_name: group_name.map(|value| value.to_string()),
            group_found,
            total_candidates: symbols.len(),
            deduped_symbols: symbols.len(),
        },
    }
}

pub(super) fn sample_watchlist_with_candle_error() -> WatchlistMarketDataView {
    let security = Security::new(Market::Us, "AAPL");
    WatchlistMarketDataView {
        symbol_count: 1,
        view: MarketDataView {
            results: vec![MarketDataViewEntry {
                security: security.clone(),
                snapshot: Some(BasicQuote {
                    security: security.clone(),
                    name: Some("AAPL".to_string()),
                    is_suspended: false,
                    cur_price: 100.0,
                    last_close_price: 99.0,
                    open_price: 99.5,
                    high_price: 100.5,
                    low_price: 98.5,
                    volume: 10,
                    turnover: 1000.0,
                    turnover_rate: 0.1,
                    amplitude: 0.2,
                    update_time: Some("2026-06-27 12:00:00".to_string()),
                    update_timestamp: Some(1.0),
                }),
                snapshot_source: Some(GetSnapshotSource::OpenD),
                quote_display: Some(MarketDataQuoteDisplay {
                    last: Some("100.000000".to_string()),
                    change: Some("1.000000".to_string()),
                    change_rate: Some("1.010101".to_string()),
                }),
                quote_source: None,
                quote_time: None,
                market_snapshot: None,
                fallback_source: None,
                fallback_reason: None,
                fallback_time: None,
                candles: vec![CandlesView {
                    symbol: security,
                    period: crate::KlinePeriod::Min15,
                    items: Vec::new(),
                    freshness: None,
                    status: FeedDataStatus::Failed,
                }],
                errors: vec![MarketDataViewError {
                    scope: MarketDataViewErrorScope::Candle(crate::KlinePeriod::Min15),
                    message: "kline failed".to_string(),
                }],
            }],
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

pub(super) fn membership_result(
    symbols: &[&str],
    group_name: Option<&str>,
) -> super::super::ipc::TuiMembershipResult {
    let symbol_views = symbols
        .iter()
        .map(|code| {
            let symbol = Security::new(Market::Us, *code);
            WatchlistSymbolView {
                symbol: symbol.clone(),
                display: SymbolDisplay {
                    market: "US".to_string(),
                    code: (*code).to_string(),
                    name: Some((*code).to_string()),
                    label: format!("US.{code}"),
                },
                subscribed: false,
                quote_status: FeedDataStatus::NotRequested,
                freshness: None,
            }
        })
        .collect::<Vec<_>>();
    super::super::ipc::TuiMembershipResult {
        status: sample_status(0, 0),
        watchlist: WatchlistView {
            source: WatchlistSource::SelectedGroups,
            load_status: if symbols.is_empty() {
                WatchlistLoadStatus::Empty
            } else {
                WatchlistLoadStatus::Complete
            },
            groups: vec![WatchlistGroupView {
                name: group_name.unwrap_or("All").to_string(),
                group_type: crate::WatchlistGroupType::Custom,
                symbols: symbol_views,
                symbol_count: symbols.len(),
            }],
            total_symbols: symbols.len(),
            subscribed_count: 0,
            warnings: Vec::new(),
        },
        groups: Some(sample_groups_view()),
        groups_error: None,
        requested_group: group_name.map(|value| value.to_string()),
    }
}

pub(super) fn load_result(
    symbols: &[&str],
    group_name: Option<&str>,
    group_found: bool,
) -> super::super::ipc::TuiLoadResult {
    super::super::ipc::TuiLoadResult {
        status: sample_status(4, 2),
        watchlist: sample_watchlist(symbols, group_name, group_found),
        groups: Some(sample_groups_view()),
        groups_error: None,
    }
}
