use moo_domain::{
    KlinePeriod, Market, MarketDataFeed, Security, SubType, WatchlistGroupFilter,
    WatchlistGroupName, WatchlistModifyOperation, WatchlistMoveDirection,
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
    GetUsFiveMinuteGainers {
        request_id: Option<u64>,
    },
    GetUsIndustryMovers {
        request_id: Option<u64>,
    },

    GetMarketBreadth {
        request_id: Option<u64>,
        market: Market,
    },
}
