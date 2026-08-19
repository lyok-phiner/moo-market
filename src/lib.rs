pub mod api;
pub mod app;
#[cfg(test)]
pub mod audit;
pub mod bar_aggregator;
pub mod client;
pub mod config;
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
pub use rs_store::core::LiveRsEnvelope;
pub mod session_cache_ingestion;
pub mod session_cache_query;
pub mod timeline_handoff_trace;
pub mod timeline_normalization;
pub mod transport;
pub use moo_performance as performance;
pub mod proto;
pub mod release;
pub mod runtime_health;
pub use moo_security as security;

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
pub use config::{
    load_app_config, load_app_config_from, load_semantic_settings, migrate_legacy_rs_benchmark,
    resolve_rs_policy, resolve_semantic_settings_path, save_semantic_settings, AppConfig,
    AppConfigOverrides, IndicatorsConfig, MooConfig, RelativeStrengthConfig, SemanticUserSettings,
};
pub use error::{ErrorClass, MooError};
pub use moo_daemon_models::{
    BasicQuotePolicyStats, DaemonDiagnosticsStatus, DaemonHello, DaemonStats, DaemonStatus,
    KlinePolicyStats, OpenDConnectionState, OpenDConnectionStatus, OrderBookPolicyStats,
    RefreshStatus, RefreshWatchlistResult, StartupFeedAcquisitionResult, StartupFeedFailure,
    StartupFeedFailureKind, StartupFeedStatus, TickerPolicyStats, TimelinePolicyStats,
};
pub use moo_domain::{
    aggregate_snapshot, AggregatedCandle, BenchmarkId, CandleChartUniverse, CandleCompleteness,
    CandleDataStatus, CandleIntervalMinutes, CandleResourceDiff, CanonicalCandle,
    CanonicalCandleSnapshot, CanonicalCandleUpdate, CanonicalCompletedSeries, CanonicalFormingBar,
    CanonicalMinuteProvenance, CanonicalMinuteRevision, CanonicalMinuteSeriesMeta,
    CanonicalOhlcvBar, CanonicalProvenanceTrust, CanonicalSeriesKey, CanonicalSessionState,
    DomainError, OneMinuteBar, RsBenchmarkPolicy, RsCanonicalProvenance, RsComputationContext,
};
pub use moo_domain::{
    IpcEventCapability, ProductBootstrapError, ProductBundleEntry, ProductCapability,
    ProductEnvelope, ProductId, ProductKind, ProductLayer, ProductManifest, ProductManifestEntry,
    ProductQuality, ProductSnapshot, ProductState, ResourceRevision, SnapshotBundle, SnapshotKind,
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
    IpcCodec, IpcEvent, IpcMessage, IpcRequest, IpcResponse, IpcStage, IpcTransportError,
    JsonIpcCodec,
};
pub use opend::{
    InitConnectInfo, OpendRateLimitConfig, OpendRateLimitKey, OpendRateLimitManager,
    OpendRequester, RateLimitBucketStats, RateLimitDecision, RateLimitManagerStats, RateLimitMode,
    RateLimitPolicy, RateLimitPolicySnapshot,
};
