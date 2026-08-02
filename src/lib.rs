pub mod api;
pub mod app;
#[cfg(test)]
pub mod audit;
pub mod bar_aggregator;
pub mod client;
pub mod config;
pub mod curve;
pub mod daemon;
pub mod diagnostics;
pub mod error;
pub mod etf_manifest;
pub mod ipc;
pub mod normalizer;
pub mod opend;
pub mod opend_callback;
pub mod opend_connection;
pub mod rs_pipeline;
pub mod rs_store;
pub mod session_cache_ingestion;
pub mod session_cache_query;
pub mod subscription;
mod timeline_handoff_trace;
pub mod timeline_normalization;
pub use moo_performance as performance;
pub mod proto;
pub mod release;
pub mod runtime_health;
pub use moo_security as security;
pub mod transport;
pub mod tui;
pub mod tui_curve;
pub mod tui_renderer;
pub mod tui_rs_data;
pub mod watchlist_runtime;

pub use api::{
    classify_constituents, BasicQuote, BasicQuoteStream, CandleView, CandlesView,
    CustomGroupMutationResult, CustomGroupMutationStatus, CustomGroupSetResult,
    CustomGroupSymbolOp, DataFreshness, FeedDataStatus, GetBasicQuoteResult, GetCandlesResult,
    GetMarketSnapshotResult, GetOrderBookResult, GetPlateSetResult, GetSnapshotResult,
    GetSnapshotSource, GetTickerResult, GetTimelineResult, GetWatchlistGroupsResult,
    GetWatchlistSecuritiesResult, IgnoredWatchlistItem, IndustryConstituentQuote,
    IndustryDetailResult, IndustryMonitorEntry, KlineFeedStatus, KlinePeriod, Market,
    MarketBreadthSnapshot, MarketDataFallbackSource, MarketDataFeed, MarketDataQuoteDisplay,
    MarketDataQuoteSource, MarketDataView, MarketDataViewEntry, MarketDataViewError,
    MarketDataViewErrorScope, MarketSessionMetadata, MarketSnapshotQuote, MarketState,
    MarketStateKind, MarketStateSource, ModifyWatchlistRequest, ModifyWatchlistResult, MooClient,
    OrderBookLevelView, OrderBookSnapshot, OrderBookView, PlateInfo, PlateSetType, QuoteView,
    RiseFallDistributionType, RiseFallRange, Security, SecurityType, SubType, SymbolDisplay,
    SymbolFeedStatus, SymbolView, SymbolViewWarning, TickDirection, TickerItemView, TickerView,
    TimelineAcquisitionState, TimelineAggregate, TimelineDataset, TimelineDatasetKey,
    TimelineDatasetSource, TimelineInterval, TimelineKeyResetRequired, TimelineKeySnapshot,
    TimelineKeyStatusUpdate, TimelinePointView, TimelineResetRequired, TimelineSessionScope,
    TimelineSnapshot, TimelineStatus, TimelineStatusUpdate, TimelineUpdateResult, TimelineView,
    UsIndustryDirectionalRankings, WatchlistGroup, WatchlistGroupFilter, WatchlistGroupName,
    WatchlistGroupSummary, WatchlistGroupType, WatchlistGroupTypeFilter, WatchlistGroupView,
    WatchlistGroupsDiagnostics, WatchlistGroupsSource, WatchlistGroupsView, WatchlistIgnoreReason,
    WatchlistItem, WatchlistLoadStatus, WatchlistMarketDataView,
    WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource, WatchlistModifyOp,
    WatchlistModifyOperation, WatchlistMoveDirection, WatchlistMutationFence,
    WatchlistReorderOutcome, WatchlistReorderResult, WatchlistSecurityType, WatchlistSnapshot,
    WatchlistSource, WatchlistSymbolView, WatchlistView, WatchlistWarning,
};
pub use config::{load_app_config, load_app_config_from, AppConfig, AppConfigOverrides, MooConfig};
pub use daemon::{
    cleanup_socket_path, is_opend_rate_limit_error, prepare_socket_path, BasicQuotePolicyStats,
    BootstrapSource, CustomGroupCache, DaemonEvent, DaemonQuoteClient, DaemonRuntimeConfig,
    DaemonService, DaemonStatus, DaemonWatchlistClient, KlinePolicyStats, OpenDConnectionState,
    OpenDConnectionStatus, OrderBookPolicyStats, PersistedSubscription, RefreshStatus,
    RefreshWatchlistResult, StartupFeedAcquisitionResult, StartupFeedFailure,
    StartupFeedFailureKind, StartupFeedStatus, SubscriberId, SubscriptionLease, TickerPolicyStats,
    TimelinePolicyStats, WatchlistBootstrapMode, WatchlistGroupSelection,
};
pub use error::{ErrorClass, MooError};
pub use moo_domain::{
    ProductBootstrapError, ProductBundleEntry, ProductCapability, ProductEnvelope, ProductId,
    ProductKind, ProductLayer, ProductManifest, ProductManifestEntry, ProductQuality,
    ProductSnapshot, ProductState, ResourceRevision, SnapshotBundle, SnapshotKind,
};

impl From<moo_config_foundation::ConfigError> for MooError {
    fn from(error: moo_config_foundation::ConfigError) -> Self {
        match error {
            moo_config_foundation::ConfigError::Invalid(message) => {
                MooError::InvalidConfig(message)
            }
        }
    }
}
pub use ipc::{
    IpcCodec, IpcEvent, IpcMessage, IpcRequest, IpcResponse, IpcServer, IpcServerConfig, IpcStage,
    IpcTransportError, JsonIpcCodec,
};
pub use opend::{
    InitConnectInfo, OpendRateLimitConfig, OpendRateLimitKey, OpendRateLimitManager,
    OpendRequester, RateLimitBucketStats, RateLimitDecision, RateLimitManagerStats, RateLimitMode,
    RateLimitPolicy, RateLimitPolicySnapshot,
};
