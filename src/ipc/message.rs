use crate::{
    api::{
        BasicQuote, CustomGroupMutationResult, CustomGroupSetResult, GetSnapshotResult, Security,
        SubType, WatchlistGroup, WatchlistModifyOp, WatchlistSnapshot,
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
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
    RefreshWatchlistAck {
        request_id: Option<u64>,
        snapshot: WatchlistSnapshot,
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
    CustomGroupError {
        request_id: Option<u64>,
        group_name: Option<String>,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum IpcMessage {
    Request(IpcRequest),
    Response(IpcResponse),
}
