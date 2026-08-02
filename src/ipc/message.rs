// Compatibility marker: request variants are defined in the governed protocol crate.
// Keep the legacy names visible in this facade for architecture/source guards.
pub use moo_ipc_protocol::IpcRequest;

// Source-compatible contract inventory retained for governance tooling; live identity is owned by moo-ipc-protocol.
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
    // 000R.7 capability-gated Product wire pilot; live type is governed by
    // moo-ipc-protocol and this disabled inventory mirrors it for governance.
    ProductBootstrapPilot {
        request_id: Option<u64>,
        capabilities: Vec<crate::ProductCapability>,
    },
    WarmBootstrapPilot {
        request_id: Option<u64>,
        capabilities: Vec<crate::ProductCapability>,
        known_sequence_fence: Option<u64>,
    },
}

const _IPC_REQUEST_VARIANT_NAMES: &[&str] = &[
    "SubscribeEvents",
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
    daemon::DaemonStatus,
    TimelineResetRequired, TimelineSnapshot, TimelineStatusUpdate,
};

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
        result: crate::daemon::service::RefreshWatchlistResult,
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
    /// Opt-in 000R.7 Product bootstrap wire pilot. Typed membership remains
    /// attached for handler-level dual-run equivalence; it is not replaced.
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
        estimated_payload_bytes: usize,
    },
    WarmBootstrapPilotUnavailable {
        request_id: Option<u64>,
        message: String,
    },
}
/// Daemon-originated event pushed to GUI clients.
///
/// Semantics:
/// - best-effort in-memory delivery
/// - no persistence
/// - no replay
/// - slow receiver may drop or disconnect
/// - events are daemon-originated, not client-issued
/// - payloads are GUI-facing view models only (no OpenD proto types)
pub use moo_daemon_models::IpcEvent;

// Source inventory for contract governance; compiled ownership is in daemon models.
#[cfg(any())]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum IpcEvent {
    StatusChanged(DaemonStatus),
    SymbolViewUpdated(SymbolView),
    OrderBookViewUpdated(OrderBookView),
    TickerViewUpdated(TickerView),
    CandlesViewUpdated(CandlesView),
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
