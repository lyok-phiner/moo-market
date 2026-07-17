use crate::{
    daemon::{
        BasicQuotePolicyStats, DaemonDiagnosticsStatus, DaemonStats, KlinePolicyStats,
        OrderBookPolicyStats, TickerPolicyStats, TimelinePolicyStats,
    },
    DaemonStatus, MarketDataView, MarketDataViewEntry, RefreshStatus, StartupFeedStatus,
    WatchlistMarketDataView, WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
};

pub(super) fn sample_status() -> DaemonStatus {
    DaemonStatus {
        opend: Default::default(),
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
            core_symbols: Vec::new(),
            watchlist_group_configured: false,
            ..Default::default()
        },
        last_refresh: RefreshStatus::NotRun,
        rate_limit_status: vec![],
    }
}

pub(super) fn sample_watchlist(entry: MarketDataViewEntry) -> WatchlistMarketDataView {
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
