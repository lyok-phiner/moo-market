//! 000S.21 — narrow daemon capability contracts (daemon-core owned).

use moo::DaemonStatus;

/// Status/Health capability: the GetStatus handler's actual compile-cluster
/// need. `opend_status()` belongs to the watchlist cluster (handlers_watchlist)
/// and `record_ipc_request()` is dispatch-level accounting (option B: it stays
/// a daemon-side hook in the dispatch, not part of this capability).
pub trait StatusHealthCapability: Send + Sync {
    fn status(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = DaemonStatus> + Send + '_>>;
}

/// Watchlist capability (000S.23): the watchlist/configured-groups IPC
/// cluster's compile-cluster need. Returns registered contracts only.
/// `opend_status()`'s only cluster use is the connection generation (S21
/// decision), so the capability exposes `opend_connection_generation()`.
/// Market-data reads used by the old watchlist handler file
/// (`symbol_view`, `get_watchlist_market_data_view`) are NOT absorbed; they
/// were relocated to the feed-views (market-data views) cluster.
pub trait WatchlistCapability: Send + Sync {
    fn watchlist_snapshot(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = moo_domain::WatchlistSnapshot> + Send + '_>,
    >;
    fn watchlist_view(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = moo_domain::WatchlistView> + Send + '_>>;
    fn configured_watchlist_group(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo::WatchlistGroupName>> + Send + '_>,
    >;
    fn opend_connection_generation(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = u64> + Send + '_>>;
    fn get_watchlist_securities_from_opend(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo::GetWatchlistSecuritiesResult, moo::MooError>,
                > + Send
                + '_,
        >,
    >;
    fn watchlist_membership_publication(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = moo_domain::WatchlistMembershipPublication>
                + Send
                + '_,
        >,
    >;
    fn commit_configured_watchlist_membership(
        &self,
        expected_version: u64,
        group: moo::WatchlistGroupName,
        ordered_members: Vec<moo::Security>,
        connection_generation: u64,
        source: moo_domain::WatchlistPublicationSource,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::WatchlistMembershipPublication, moo::MooError>,
                > + Send
                + '_,
        >,
    >;
    fn modify_watchlist_foundation(
        &self,
        request: moo::ModifyWatchlistRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::ModifyWatchlistResult, moo::MooError>>
                + Send
                + '_,
        >,
    >;
    fn fetch_watchlist_groups_from_opend(
        &self,
        filter: moo::WatchlistGroupFilter,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::GetWatchlistGroupsResult, moo::MooError>>
                + Send
                + '_,
        >,
    >;
    fn get_exact_custom_watchlist_securities(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo::GetWatchlistSecuritiesResult, moo::MooError>,
                > + Send
                + '_,
        >,
    >;
    fn get_remote_custom_watchlist_groups(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo_domain::WatchlistGroupsView, moo::MooError>>
                + Send
                + '_,
        >,
    >;
    fn refresh_watchlist_runtime(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::RefreshWatchlistResult, moo::MooError>>
                + Send
                + '_,
        >,
    >;
    fn list_configured_custom_groups(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<moo::WatchlistGroup>, moo::MooError>>
                + Send
                + '_,
        >,
    >;
    fn get_configured_custom_group_symbols<'a>(
        &'a self,
        group_name: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<moo::WatchlistItem>, moo::MooError>>
                + Send
                + 'a,
        >,
    >;
    fn add_symbols_to_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupMutationResult, moo::MooError>>
                + Send
                + 'a,
        >,
    >;
    fn remove_symbols_from_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupMutationResult, moo::MooError>>
                + Send
                + 'a,
        >,
    >;
    fn reorder_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        security: moo::Security,
        direction: moo::WatchlistMoveDirection,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::WatchlistReorderResult, moo::MooError>>
                + Send
                + 'a,
        >,
    >;
    fn set_configured_custom_group_symbols<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupSetResult, moo::MooError>>
                + Send
                + 'a,
        >,
    >;
    fn modify_configured_watchlist<'a>(
        &'a self,
        group_name: &'a str,
        op: moo::WatchlistModifyOp,
        securities: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo_domain::WatchlistSnapshot, moo::MooError>>
                + Send
                + 'a,
        >,
    >;
}

/// WarmBootstrap capability (000S.26): the warm-bootstrap pilot cluster's own
/// compile-cluster need — warm-cached view reads + warm-bootstrap accounting.
/// The handler also needs watchlist-membership and daemon-status reads; those
/// come from their owning capabilities (WatchlistCapability,
/// StatusHealthCapability) via bounded multi-capability injection, so this
/// capability absorbs no watchlist/status logic. Contracts only (SymbolView,
/// TimelineView, CandlesView in moo-domain).
pub trait WarmBootstrapCapability: Send + Sync {
    fn record_warm_bootstrap_attempt(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>>;
    fn record_warm_bootstrap_fallback(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>>;
    fn record_warm_bootstrap_success(
        &self,
        products: usize,
        bytes: usize,
        latency_us: u64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>>;
    fn warm_cached_symbol_views<'a>(
        &'a self,
        symbols: &'a [moo_domain::Security],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<moo_domain::SymbolView>> + Send + 'a>>;
    fn warm_cached_timeline_view(
        &self,
        security: moo_domain::Security,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo_domain::TimelineView>> + Send + '_>,
    >;
    fn warm_cached_candles_view(
        &self,
        security: moo_domain::Security,
        period: moo::KlinePeriod,
        limit: usize,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo_domain::CandlesView>> + Send + '_>,
    >;
}

/// Industry/Market capability (000S.27, final planned cluster): the
/// industry-movers and market-breadth IPC handlers' compile-cluster need.
/// Returns registered domain contracts only (UsIndustryDirectionalRankings,
/// MarketBreadthSnapshot in moo-domain). No watchlist/status/subscription/
/// market-data-view methods; no god trait.
pub trait IndustryMarketCapability: Send + Sync {
    fn us_industry_movers(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::UsIndustryDirectionalRankings, moo::MooError>,
                > + Send
                + '_,
        >,
    >;
    fn get_rise_fall_distribution(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::MarketBreadthSnapshot, moo::MooError>,
                > + Send
                + '_,
        >,
    >;
}
