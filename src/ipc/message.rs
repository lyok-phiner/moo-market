pub use moo_ipc_protocol::IpcRequest;
#[cfg(any())]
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
    GetCanonicalCompletedSeries {
        request_id: Option<u64>,
        symbol: Security,
    },
    RefreshStaticMetadata {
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
    ProductBootstrapPilot {
        request_id: Option<u64>,
        capabilities: Vec<crate::ProductCapability>,
    },
    WarmBootstrapPilot {
        request_id: Option<u64>,
        capabilities: Vec<crate::ProductCapability>,
        known_sequence_fence: Option<u64>,
    },
    ResidentManifestSnapshot {
        request_id: Option<u64>,
        capabilities: Vec<crate::ProductCapability>,
        after_sequence: Option<u64>,
    },
    SubscribeEventsWithCapabilities {
        request_id: Option<u64>,
        event_capabilities: Vec<crate::IpcEventCapability>,
    },
}
const _IPC_REQUEST_VARIANT_NAMES: &[&str] = &[
    "SubscribeEvents",
    "SubscribeEventsWithCapabilities",
    "AddSymbolsToCustomGroup",
    "RemoveSymbolsFromCustomGroup",
    "ListCustomGroups",
    "GetTimelineViewByKey",
    "GetTimelineSnapshotByKey",
    "WatchTimelineByKey",
    "UnwatchTimelineByKey",
    "ResyncTimelineByKey",
];
use crate::{
    api::{
        BasicQuote, CandlesView, CustomGroupMutationResult, CustomGroupSetResult,
        GetSnapshotResult, MarketBreadthSnapshot, MarketDataFeed, OrderBookView, Security, SubType,
        SymbolView, TickerView, TimelineView, UsIndustryDirectionalRankings, WatchlistGroup,
        WatchlistGroupName, WatchlistGroupsView, WatchlistModifyOp, WatchlistModifyOperation,
        WatchlistSnapshot, WatchlistView,
    },
    TimelineResetRequired, TimelineSnapshot, TimelineStatusUpdate,
};
use moo_daemon_models::DaemonStatus;
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum IpcResponse {
    SubscribeAck {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    SubscribeError {
        request_id: Option<u64>,
        message: String,
    },
    UnsubscribeAck {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    UnsubscribeError {
        request_id: Option<u64>,
        message: String,
    },
    EventsSubscribed {
        request_id: Option<u64>,
    },
    EventsSubscribedWithCapabilities {
        request_id: Option<u64>,
        accepted_capabilities: Vec<crate::IpcEventCapability>,
    },
    GetSnapshotResult {
        request_id: Option<u64>,
        results: Vec<GetSnapshotResult>,
    },
    GetSnapshotError {
        request_id: Option<u64>,
        message: String,
    },
    MarketDataSnapshot {
        security: Security,
        quote: BasicQuote,
    },
    MarketDataUpdate {
        security: Security,
        quote: BasicQuote,
    },
    Status {
        request_id: Option<u64>,
        status: DaemonStatus,
    },
    DaemonHello {
        request_id: Option<u64>,
        hello: moo_daemon_models::DaemonHello,
    },
    WatchlistSnapshot {
        request_id: Option<u64>,
        snapshot: WatchlistSnapshot,
    },
    WatchlistView {
        request_id: Option<u64>,
        view: WatchlistView,
    },
    SymbolView {
        request_id: Option<u64>,
        view: SymbolView,
    },
    OrderBookView {
        request_id: Option<u64>,
        view: OrderBookView,
    },
    TickerView {
        request_id: Option<u64>,
        view: TickerView,
    },
    CandlesView {
        request_id: Option<u64>,
        view: CandlesView,
    },
    TimelineView {
        request_id: Option<u64>,
        view: TimelineView,
    },
    TimelineSnapshot {
        request_id: Option<u64>,
        snapshot: TimelineSnapshot,
    },
    CanonicalCompletedSeries {
        request_id: Option<u64>,
        series: moo_domain::CanonicalCompletedSeries,
    },
    TimelineStatus {
        request_id: Option<u64>,
        status: TimelineStatusUpdate,
    },
    TimelineResetRequired {
        request_id: Option<u64>,
        reset: TimelineResetRequired,
    },
    MarketDataViewError {
        request_id: Option<u64>,
        message: String,
    },
    SymbolFeedsAck {
        request_id: Option<u64>,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
        view: SymbolView,
    },
    SymbolViewError {
        request_id: Option<u64>,
        message: String,
    },
    RefreshWatchlistAck {
        request_id: Option<u64>,
        snapshot: WatchlistSnapshot,
        result: moo_daemon_models::RefreshWatchlistResult,
    },
    WatchlistModifyAck {
        request_id: Option<u64>,
        group_name: String,
        securities: Vec<Security>,
        op: WatchlistModifyOp,
        snapshot: WatchlistSnapshot,
    },
    WatchlistError {
        request_id: Option<u64>,
        message: String,
    },
    ConnectionError {
        message: String,
    },
    CustomGroups {
        request_id: Option<u64>,
        groups: Vec<WatchlistGroup>,
    },
    CustomGroupSymbols {
        request_id: Option<u64>,
        group_name: String,
        items: Vec<crate::api::WatchlistItem>,
    },
    CustomGroupMutation {
        request_id: Option<u64>,
        result: CustomGroupMutationResult,
    },
    CustomGroupSet {
        request_id: Option<u64>,
        result: CustomGroupSetResult,
    },
    WatchlistReordered {
        request_id: Option<u64>,
        result: crate::WatchlistReorderResult,
    },
    CustomGroupError {
        request_id: Option<u64>,
        group_name: Option<String>,
        message: String,
    },
    MarketDataViewResult {
        request_id: Option<u64>,
        view: crate::MarketDataView,
    },
    WatchlistMarketDataViewResult {
        request_id: Option<u64>,
        view: crate::WatchlistMarketDataView,
    },
    WatchlistGroupsResult {
        request_id: Option<u64>,
        view: WatchlistGroupsView,
    },
    WatchlistGroups {
        request_id: Option<u64>,
        groups: Vec<WatchlistGroup>,
    },
    WatchlistSecurities {
        request_id: Option<u64>,
        daemon_epoch: u64,
        membership_version: u64,
        connection_generation: u64,
        group_name: WatchlistGroupName,
        securities: Vec<crate::WatchlistItem>,
    },
    WatchlistModified {
        request_id: Option<u64>,
        group_name: WatchlistGroupName,
        operation: WatchlistModifyOperation,
        symbols: Vec<Security>,
        confirmed_order: Vec<Security>,
        fence: crate::WatchlistMutationFence,
    },
    ConfiguredWatchlistGroup {
        request_id: Option<u64>,
        group_name: Option<WatchlistGroupName>,
    },
    UsIndustryDirectionalRankings {
        request_id: Option<u64>,
        result: UsIndustryDirectionalRankings,
    },
    MarketBreadth {
        request_id: Option<u64>,
        snapshot: MarketBreadthSnapshot,
    },
    ProductBootstrapPilot {
        request_id: Option<u64>,
        capability: crate::ProductCapability,
        manifest: crate::ProductManifest,
        snapshots: crate::SnapshotBundle,
        typed_membership: WatchlistSnapshot,
        estimated_payload_bytes: usize,
    },
    ProductBootstrapPilotUnavailable {
        request_id: Option<u64>,
        message: String,
    },
    WarmBootstrapPilot {
        request_id: Option<u64>,
        capability: crate::ProductCapability,
        daemon_epoch: u64,
        source_generation: u64,
        session_identity: String,
        status: DaemonStatus,
        watchlist: WatchlistView,
        sequence_fence: u64,
        membership_version: u64,
        membership: WatchlistSnapshot,
        symbol_views: Vec<SymbolView>,
        timeline_views: Vec<TimelineView>,
        candles_views: Vec<CandlesView>,
        estimated_payload_bytes: usize,
    },
    WarmBootstrapPilotUnavailable {
        request_id: Option<u64>,
        message: String,
    },
    ResidentManifestSnapshot {
        request_id: Option<u64>,
        capability: crate::ProductCapability,
        manifest: moo_domain::ResidentManifest<moo_domain::CanonicalProductPayload>,
        sequence_fence: u64,
        replay: moo_domain::ResidentReplay<moo_domain::CanonicalProductPayload>,
        estimated_payload_bytes: usize,
    },
    ResidentManifestSnapshotUnavailable {
        request_id: Option<u64>,
        message: String,
    },
    /// Result of an explicit static metadata refresh (P192).
    RefreshStaticMetadataResult {
        request_id: Option<u64>,
        revision: u64,
        status: crate::ipc::StaticMetadataRefreshStatus,
        retry_after_ms: Option<u64>,
        refresh_required_cleared: bool,
        error: Option<String>,
    },
}
pub use moo_daemon_models::IpcEvent;
// Source inventory for contract governance.
#[cfg(any())]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IpcEvent {
    StatusChanged(DaemonStatus),
    SymbolViewUpdated(SymbolView),
    OrderBookViewUpdated(OrderBookView),
    TickerViewUpdated(TickerView),
    CandlesViewUpdated(CandlesView),
    CanonicalCandleSnapshot(moo_domain::CanonicalCandleSnapshot),
    CanonicalCandleUpdate(moo_domain::CanonicalCandleUpdate),
    TimelineViewUpdated(TimelineView),
    TimelineSnapshotUpdated(TimelineSnapshot),
    TimelineReplacement(TimelineSnapshot),
    TimelineStatus(TimelineStatusUpdate),
    TimelineResetRequired(TimelineResetRequired),
    TimelineSnapshotUpdatedByKey(TimelineKeySnapshot),
    TimelineReplacementByKey(TimelineKeySnapshot),
    TimelineStatusByKey(TimelineKeyStatusUpdate),
    TimelineResetRequiredByKey(TimelineKeyResetRequired),
    Heartbeat { unix_ms: i64 },
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum IpcMessage {
    Request(IpcRequest),
    Response(IpcResponse),
    Event(IpcEvent),
}
