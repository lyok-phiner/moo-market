use moo_domain::{
    KlinePeriod, Market, MarketDataFeed, Security, SubType, TimelineDatasetKey,
    WatchlistGroupFilter, WatchlistGroupName, WatchlistModifyOperation, WatchlistMoveDirection,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IpcRequest {
    Subscribe {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    Unsubscribe {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    GetSnapshot {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    GetStatus {
        request_id: Option<u64>,
    },
    GetDaemonHello {
        request_id: Option<u64>,
    },
    GetWatchlist {
        request_id: Option<u64>,
    },
    GetWatchlistView {
        request_id: Option<u64>,
    },
    GetSymbolView {
        request_id: Option<u64>,
        symbol: Security,
    },
    GetOrderBookView {
        request_id: Option<u64>,
        symbol: Security,
    },
    GetTickerView {
        request_id: Option<u64>,
        symbol: Security,
        limit: usize,
    },
    GetCandlesView {
        request_id: Option<u64>,
        symbol: Security,
        period: KlinePeriod,
        limit: usize,
    },
    GetTimelineView {
        request_id: Option<u64>,
        symbol: Security,
    },
    WatchTimeline {
        request_id: Option<u64>,
        symbol: Security,
    },
    UnwatchTimeline {
        request_id: Option<u64>,
        symbol: Security,
    },
    GetTimelineSnapshot {
        request_id: Option<u64>,
        symbol: Security,
    },
    ResyncTimeline {
        request_id: Option<u64>,
        symbol: Security,
        known_generation: Option<u64>,
        known_revision: Option<u64>,
    },
    GetTimelineViewByKey {
        request_id: Option<u64>,
        key: TimelineDatasetKey,
    },
    GetTimelineSnapshotByKey {
        request_id: Option<u64>,
        key: TimelineDatasetKey,
    },
    GetCanonicalCompletedSeries {
        request_id: Option<u64>,
        symbol: Security,
    },
    WatchTimelineByKey {
        request_id: Option<u64>,
        key: TimelineDatasetKey,
    },
    UnwatchTimelineByKey {
        request_id: Option<u64>,
        key: TimelineDatasetKey,
    },
    ResyncTimelineByKey {
        request_id: Option<u64>,
        key: TimelineDatasetKey,
        known_generation: Option<u64>,
        known_revision: Option<u64>,
    },
    EnsureSymbolFeeds {
        request_id: Option<u64>,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    },
    ReleaseSymbolFeeds {
        request_id: Option<u64>,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    },
    SubscribeEvents {
        request_id: Option<u64>,
    },
    RefreshWatchlist {
        request_id: Option<u64>,
    },
    AddToWatchlist {
        request_id: Option<u64>,
        group_name: String,
        securities: Vec<Security>,
    },
    RemoveFromWatchlist {
        request_id: Option<u64>,
        group_name: String,
        securities: Vec<Security>,
    },
    ListCustomGroups {
        request_id: Option<u64>,
        force_refresh: Option<bool>,
    },
    GetCustomGroupSymbols {
        request_id: Option<u64>,
        group_name: String,
    },
    AddSymbolsToCustomGroup {
        request_id: Option<u64>,
        group_name: String,
        securities: Vec<Security>,
    },
    RemoveSymbolsFromCustomGroup {
        request_id: Option<u64>,
        group_name: String,
        securities: Vec<Security>,
    },
    SetCustomGroupSymbols {
        request_id: Option<u64>,
        group_name: String,
        securities: Vec<Security>,
    },
    MoveWatchlistItem {
        request_id: Option<u64>,
        mutation_id: u64,
        base_membership_generation: u64,
        base_connection_generation: u64,
        group_name: String,
        security: Security,
        direction: WatchlistMoveDirection,
    },
    GetMarketDataView {
        request_id: Option<u64>,
        symbols: Vec<Security>,
        periods: Vec<KlinePeriod>,
    },
    GetWatchlistMarketDataView {
        request_id: Option<u64>,
        group_name: Option<String>,
        periods: Vec<KlinePeriod>,
    },
    GetWatchlistGroups {
        request_id: Option<u64>,
    },
    /// Explicit user-driven refresh of daemon-owned quasi-static watchlist
    /// metadata (custom groups only). Daemon single-flight + cooldown guarded.
    RefreshStaticMetadata {
        request_id: Option<u64>,
    },
    GetWatchlistGroupsFromOpend {
        request_id: Option<u64>,
        filter: WatchlistGroupFilter,
    },
    GetWatchlistSecurities {
        request_id: Option<u64>,
        group_name: WatchlistGroupName,
    },
    ModifyWatchlist {
        request_id: Option<u64>,
        group_name: WatchlistGroupName,
        operation: WatchlistModifyOperation,
        symbols: Vec<Security>,
    },
    GetConfiguredWatchlistGroup {
        request_id: Option<u64>,
    },
    GetConfiguredWatchlistSecurities {
        request_id: Option<u64>,
    },
    ModifyConfiguredWatchlist {
        request_id: Option<u64>,
        mutation_id: u64,
        base_membership_generation: u64,
        base_connection_generation: u64,
        group_name: WatchlistGroupName,
        operation: WatchlistModifyOperation,
        symbols: Vec<Security>,
    },
    GetUsIndustryMovers {
        request_id: Option<u64>,
    },

    GetMarketBreadth {
        request_id: Option<u64>,
        market: Market,
    },
    /// Opt-in 000R.7 Product bootstrap wire pilot. Legacy clients never send
    /// this variant and all legacy requests remain unchanged.
    ProductBootstrapPilot {
        request_id: Option<u64>,
        capabilities: Vec<moo_domain::ProductCapability>,
    },
    /// Opt-in S2 warm bootstrap. Legacy typed startup remains fallback.
    WarmBootstrapPilot {
        request_id: Option<u64>,
        capabilities: Vec<moo_domain::ProductCapability>,
        known_sequence_fence: Option<u64>,
    },
    /// S7 capability-gated resident snapshot plus bounded replay request.
    ResidentManifestSnapshot {
        request_id: Option<u64>,
        capabilities: Vec<moo_domain::ProductCapability>,
        after_sequence: Option<u64>,
    },
    /// Opt-in event stream subscription with declared capabilities.
    /// The daemon filters the outbound event stream based on the
    /// capabilities the client advertises.  Clients that send plain
    /// `SubscribeEvents` receive the full unfiltered stream.
    SubscribeEventsWithCapabilities {
        request_id: Option<u64>,
        event_capabilities: Vec<moo_domain::IpcEventCapability>,
    },
}
