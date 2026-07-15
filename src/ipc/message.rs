use crate::{
    api::{
        BasicQuote, CandlesView, CustomGroupMutationResult, CustomGroupSetResult,
        GetSnapshotResult, IndustryDetailResult, KlinePeriod, MarketBreadthSnapshot,
        MarketDataFeed, OrderBookView, PeriodRankResult, Security, SubType, SymbolView, TickerView,
        TimelineView, UsIndustryDirectionalRankings, WatchlistGroup, WatchlistGroupFilter,
        WatchlistGroupName, WatchlistGroupsView, WatchlistModifyOp, WatchlistModifyOperation,
        WatchlistSnapshot, WatchlistView,
    },
    daemon::DaemonStatus,
};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
    EnsureRelativeStrengthK1m {
        request_id: Option<u64>,
        securities: Vec<Security>,
    },
    GetTimelineView {
        request_id: Option<u64>,
        symbol: Security,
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
        direction: crate::WatchlistMoveDirection,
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
    GetUsFiveMinuteGainers {
        request_id: Option<u64>,
    },
    GetUsIndustryMovers {
        request_id: Option<u64>,
    },
    GetIndustryDetail {
        request_id: Option<u64>,
        industry_code: String,
        #[serde(default)]
        force_refresh: bool,
    },
    GetMarketBreadth {
        request_id: Option<u64>,
        market: crate::Market,
    },
}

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
    KlineHistory {
        request_id: Option<u64>,
        results: Vec<KlineHistoryResult>,
    },
    KlineHistoryError {
        request_id: Option<u64>,
        status: KlineHistoryStatus,
        message: String,
    },
    TimelineView {
        request_id: Option<u64>,
        view: TimelineView,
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
    UsFiveMinuteGainersResult {
        request_id: Option<u64>,
        result: PeriodRankResult,
    },
    UsIndustryDirectionalRankings {
        request_id: Option<u64>,
        result: UsIndustryDirectionalRankings,
    },
    MarketBreadth {
        request_id: Option<u64>,
        snapshot: MarketBreadthSnapshot,
    },
    IndustryDetailResult {
        request_id: Option<u64>,
        result: IndustryDetailResult,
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub struct KlineCandleView {
    pub security: Security,
    pub period: KlinePeriod,
    pub time_key: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: Option<u64>,
    pub turnover: Option<f64>,
    pub is_blank: bool,
    pub update_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum KlineHistoryStatus {
    Ready,
    AlreadyReady,
    SubscriptionFailed,
    GetKlFailed,
    MalformedResponse,
    SecurityMismatch,
    IntervalMismatch,
    Internal,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KlineHistoryResult {
    pub security: Security,
    pub period: KlinePeriod,
    pub status: KlineHistoryStatus,
    pub candles: Vec<KlineCandleView>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum IpcEvent {
    StatusChanged(DaemonStatus),
    SymbolViewUpdated(SymbolView),
    OrderBookViewUpdated(OrderBookView),
    TickerViewUpdated(TickerView),
    CandlesViewUpdated(CandlesView),
    KlineUpdated { candle: KlineCandleView },
    TimelineViewUpdated(TimelineView),
    Heartbeat { unix_ms: i64 },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum IpcMessage {
    Request(IpcRequest),
    Response(IpcResponse),
    Event(IpcEvent),
}
