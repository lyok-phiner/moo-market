use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use tokio::{
    sync::{mpsc, watch, Mutex},
    task::JoinHandle,
    time::Instant,
};

use crate::daemon::{
    kline_cache::KlineCache,
    lifecycle_config::{WatchlistBootstrapMode, WatchlistGroupSelection},
    snapshot_cache::SnapshotCache,
    watchlist::CustomGroupCache,
    watchlist_cache::GroupMembershipCacheEntry,
    DaemonStats,
};
use moo::api::{
    GetCandlesResult, GetTickerResult, KlinePeriod, MooClient, OrderBookSnapshot, Security,
    TimelineRepository, TimelineService, WatchlistSnapshot,
};
use moo_subscription_runtime::{FeedLeaseTable, SubscriberId, SubscriptionKey, SubscriptionTable};

use moo_daemon_models::IpcEvent;

use super::{
    us_industry_monitor::UsIndustryMonitor, DaemonEvent, DaemonQuoteClient, RefreshStatus,
    StartupFeedStatus,
};
use crate::daemon::static_metadata::OpenDStaticMetadataRepository;
use crate::daemon::OpenDConnectionStatus;
use moo_daemon_models::StaticMetadataScope;
use moo_market_data_service::MarketDataService;

#[derive(Debug, Clone)]
pub struct StaticMetadataRepositoryConfig {
    pub scope: StaticMetadataScope,
    pub cache_path: PathBuf,
}

impl StaticMetadataRepositoryConfig {
    pub fn from_persistence_path(path: impl Into<PathBuf>) -> Self {
        let path: PathBuf = path.into();
        Self {
            scope: StaticMetadataScope::default_profile(),
            cache_path: path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("static-metadata.json"),
        }
    }
}

pub struct DaemonService {
    pub(super) client: Arc<dyn DaemonQuoteClient>,
    pub(super) inner: Arc<Mutex<Inner>>,
    pub(super) min_subscription_duration: Duration,
    pub(super) persistence_path: PathBuf,
    pub(super) basic_quote_unsub_delay: Duration,
    pub(super) order_book_unsub_delay: Duration,
    pub(super) ticker_unsub_delay: Duration,
    pub(super) timeline_unsub_delay: Duration,
    pub(super) kline_unsub_delay: Duration,
    pub(super) us_industry_monitor: UsIndustryMonitor,
    pub(super) opend_status: Arc<Mutex<OpenDConnectionStatus>>,
    /// Per-group watchlist-reorder serialization locks (Phase 471 §4.4).
    /// Reorders on the same group serialize through the `Arc<Mutex<()>>`
    /// stored in this map; reorders on different groups proceed in
    /// parallel. The map is briefly held to look up the per-group lock and
    /// is never held across slow OpenD I/O.
    pub(super) watchlist_reorder_locks: Mutex<std::collections::HashMap<String, Arc<Mutex<()>>>>,
    pub(super) watchlist_membership:
        Mutex<crate::daemon::watchlist_version::WatchlistMembershipPublication>,
    /// Per-group rate-limit state with retry eligibility timing.
    pub(super) rate_limit_state:
        tokio::sync::Mutex<crate::daemon::rate_limit_state::RateLimitState>,
    /// Structured request timeline for 3213/3222 requests.
    pub(super) request_timeline:
        tokio::sync::Mutex<crate::daemon::request_timeline::RequestTimeline>,
    pub(super) static_metadata: Arc<OpenDStaticMetadataRepository>,
    #[cfg(test)]
    pub(super) reorder_reconcile_barrier:
        std::sync::Mutex<Option<super::service_watchlist_reorder::ReorderReconcileTestBarrier>>,
}

impl Default for Inner {
    fn default() -> Self {
        let (event_tx, _) = tokio::sync::broadcast::channel(256);
        Self {
            event_broadcast: event_tx,
            table: SubscriptionTable::default(),
            snapshots: SnapshotCache::default(),
            rolling_3m: crate::daemon::rolling_3m::Rolling3mStore::new(),
            rolling_3m_last_generation: None,
            subscriber_senders: HashMap::new(),
            restored_subscriptions: HashSet::new(),
            subscribed_at: HashMap::new(),
            pending_unsubscribes: HashMap::new(),
            push_router_started: false,
            next_subscriber_id: 0,
            stats: DaemonStats::default(),
            watchlist_snapshot: WatchlistSnapshot::default(),
            watchlist_group: None,
            watchlist_group_config: None,
            watchlist_groups: WatchlistGroupSelection::All,
            watchlist_max_groups: 10,
            watchlist_bootstrap_mode: WatchlistBootstrapMode::CustomGroupsOnly,
            custom_group_cache: None,
            custom_group_membership_cache: HashMap::new(),
            custom_group_cache_ttl: Duration::from_millis(30_000),
            feed_leases: FeedLeaseTable::default(),
            order_books: HashMap::new(),
            ticker_cache: HashMap::new(),
            candles_cache: HashMap::new(),
            kline_cache: KlineCache::new(),
            candle_universe: moo_domain::CandleChartUniverse::new(Vec::new()),
            candle_revision: 0,
            timeline_repository: TimelineRepository::default(),
            market_data: MarketDataService::default(),
            timeline_service: TimelineService::default(),
            timeline_generation: 0,
            basic_quote_refresh_attempted: HashSet::new(),
            basic_quote_refresh_failed: HashSet::new(),
            basic_quote_partial_released: HashSet::new(),
            basic_quote_final_released: HashSet::new(),
            order_book_partial_released: HashSet::new(),
            order_book_final_released: HashSet::new(),
            basic_quote_opend_subscribed: HashSet::new(),
            basic_quote_pending_unsubscribes: HashMap::new(),
            basic_quote_subscribe_failed: HashSet::new(),
            basic_quote_unsubscribe_failed: HashSet::new(),
            order_book_opend_subscribed: HashSet::new(),
            order_book_pending_unsubscribes: HashMap::new(),
            order_book_subscribe_failed: HashSet::new(),
            order_book_unsubscribe_failed: HashSet::new(),
            ticker_partial_released: HashSet::new(),
            ticker_final_released: HashSet::new(),
            ticker_opend_subscribed: HashSet::new(),
            ticker_pending_unsubscribes: HashMap::new(),
            ticker_subscribe_failed: HashSet::new(),
            ticker_unsubscribe_failed: HashSet::new(),
            kline_opend_subscribed: HashSet::new(),
            kline_pending_unsubscribes: HashMap::new(),
            kline_subscribe_failed: HashSet::new(),
            kline_unsubscribe_failed: HashSet::new(),
            timeline_opend_subscribed: HashSet::new(),
            timeline_pending_unsubscribes: HashMap::new(),
            timeline_subscribe_failed: HashSet::new(),
            timeline_unsubscribe_failed: HashSet::new(),
            startup_feed_result: StartupFeedStatus::NotRun,
            last_refresh: RefreshStatus::NotRun,
            previous_refresh_universe: std::collections::HashSet::new(),
            diagnostics: crate::daemon::DaemonDiagnosticsStatus {
                startup_feed_force_fail: false,
                core_symbols: Vec::new(),
                watchlist_group_configured: false,
                ..Default::default()
            },
            subscription_records: HashMap::new(),
            feed_owners: std::collections::HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SubscriptionReadiness {
    Requested,
    Active,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct SubscriptionLifecycleKey {
    pub security: Security,
    pub sub_type: moo::api::SubType,
    pub generation: u64,
}

pub(super) struct SubscriptionRecord {
    pub state: SubscriptionReadiness,
    pub in_flight: bool,
    pub readiness: watch::Sender<SubscriptionReadiness>,
}

pub(crate) struct Inner {
    pub(super) table: SubscriptionTable,
    pub(super) snapshots: SnapshotCache,
    pub(crate) rolling_3m: crate::daemon::rolling_3m::Rolling3mStore,
    pub(crate) rolling_3m_last_generation: Option<u64>,
    pub(super) subscriber_senders: HashMap<SubscriberId, mpsc::Sender<DaemonEvent>>,
    pub(crate) event_broadcast: tokio::sync::broadcast::Sender<IpcEvent>,
    pub(super) restored_subscriptions: HashSet<SubscriptionKey>,
    pub(super) subscribed_at: HashMap<SubscriptionKey, Instant>,
    pub(super) pending_unsubscribes: HashMap<SubscriptionKey, JoinHandle<()>>,
    pub(super) push_router_started: bool,
    pub(super) next_subscriber_id: u64,
    pub(super) stats: DaemonStats,
    pub(super) watchlist_snapshot: WatchlistSnapshot,
    pub(super) watchlist_group: Option<moo::WatchlistGroupName>,
    pub(super) watchlist_group_config: Option<moo::WatchlistGroupName>,
    pub(super) watchlist_groups: WatchlistGroupSelection,
    pub(super) watchlist_max_groups: usize,
    pub(super) watchlist_bootstrap_mode: WatchlistBootstrapMode,
    pub(super) custom_group_cache: Option<CustomGroupCache>,
    pub(super) custom_group_membership_cache: HashMap<String, GroupMembershipCacheEntry>,
    pub(super) custom_group_cache_ttl: Duration,
    pub(crate) feed_leases: FeedLeaseTable,
    pub(super) order_books: HashMap<Security, OrderBookSnapshot>,
    pub(super) ticker_cache: HashMap<Security, GetTickerResult>,
    pub(super) candles_cache: HashMap<(Security, KlinePeriod), GetCandlesResult>,
    pub(super) kline_cache: KlineCache,
    pub(super) candle_universe: moo_domain::CandleChartUniverse,
    pub(super) candle_revision: u64,
    pub(super) timeline_repository: TimelineRepository,
    /// Unified Product/session ownership core. Legacy stores remain runtime
    /// authority until individually accepted dual-run promotion.
    pub(super) market_data: MarketDataService,
    pub(super) timeline_service: TimelineService,
    pub(super) timeline_generation: u64,
    pub(super) basic_quote_refresh_attempted: HashSet<Security>,
    pub(super) basic_quote_refresh_failed: HashSet<Security>,
    pub(super) basic_quote_partial_released: HashSet<Security>,
    pub(super) basic_quote_final_released: HashSet<Security>,
    pub(super) order_book_partial_released: HashSet<Security>,
    pub(super) order_book_final_released: HashSet<Security>,
    pub(super) basic_quote_opend_subscribed: HashSet<Security>,
    pub(super) basic_quote_pending_unsubscribes: HashMap<Security, Instant>,
    pub(super) basic_quote_subscribe_failed: HashSet<Security>,
    pub(super) basic_quote_unsubscribe_failed: HashSet<Security>,
    pub(super) order_book_opend_subscribed: HashSet<Security>,
    pub(super) order_book_pending_unsubscribes: HashMap<Security, Instant>,
    pub(super) order_book_subscribe_failed: HashSet<Security>,
    pub(super) order_book_unsubscribe_failed: HashSet<Security>,
    pub(super) ticker_partial_released: HashSet<Security>,
    pub(super) ticker_final_released: HashSet<Security>,
    pub(super) ticker_opend_subscribed: HashSet<Security>,
    pub(super) ticker_pending_unsubscribes: HashMap<Security, Instant>,
    pub(super) ticker_subscribe_failed: HashSet<Security>,
    pub(super) ticker_unsubscribe_failed: HashSet<Security>,
    pub(super) kline_opend_subscribed: HashSet<(Security, KlinePeriod)>,
    pub(super) kline_pending_unsubscribes: HashMap<(Security, KlinePeriod), Instant>,
    pub(super) kline_subscribe_failed: HashSet<(Security, KlinePeriod)>,
    pub(super) kline_unsubscribe_failed: HashSet<(Security, KlinePeriod)>,
    pub(super) timeline_opend_subscribed: HashSet<Security>,
    pub(super) timeline_pending_unsubscribes: HashMap<Security, Instant>,
    pub(super) timeline_subscribe_failed: HashSet<Security>,
    pub(super) timeline_unsubscribe_failed: HashSet<Security>,
    /// Result of the most recent startup feed acquisition.
    pub(super) startup_feed_result: StartupFeedStatus,
    /// Result of the most recent runtime watchlist refresh.
    pub(super) last_refresh: RefreshStatus,
    /// Candidate universe from the previous runtime refresh (for diff computation).
    pub(super) previous_refresh_universe: std::collections::HashSet<moo::Security>,
    /// Diagnostic override flags for operational safety visibility.
    pub(super) diagnostics: crate::daemon::DaemonDiagnosticsStatus,
    /// Per-security feed ownership labels.
    pub(super) subscription_records: HashMap<SubscriptionLifecycleKey, SubscriptionRecord>,
    pub(super) feed_owners: std::collections::HashMap<
        moo::Security,
        std::collections::HashSet<crate::daemon::service::FeedOwnership>,
    >,
}

impl DaemonService {
    /// Explicit user-driven static metadata refresh (P192). Delegates to the
    /// daemon-owned Repository (single-flight + cooldown guarded).
    pub async fn refresh_static_metadata(
        &self,
    ) -> crate::daemon::static_metadata::StaticMetadataRefreshResult {
        self.static_metadata.refresh_static_metadata().await
    }

    pub fn new(client: Arc<MooClient>, persistence_path: impl Into<PathBuf>) -> Self {
        Self::with_min_subscription_duration(client, persistence_path, Duration::from_secs(60))
    }

    pub fn with_min_subscription_duration(
        client: Arc<MooClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
    ) -> Self {
        Self::with_quote_client(client, persistence_path, min_subscription_duration)
    }

    #[cfg(feature = "integration-test-support")]
    pub fn into_integration_timeline_harness(
        self,
    ) -> super::service_fanout::ProductionDaemonTimelineHarness {
        super::service_fanout::ProductionDaemonTimelineHarness::from_service(Arc::new(self))
    }

    pub fn with_quote_client(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
    ) -> Self {
        Self::with_quote_client_and_basic_quote_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_BASIC_QUOTE_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_basic_quote_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_order_book_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_ORDER_BOOK_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_order_book_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_ticker_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_TICKER_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_ticker_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
        ticker_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_kline_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            ticker_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_KLINE_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_kline_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
        ticker_unsub_delay: Duration,
        kline_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_timeline_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            ticker_unsub_delay,
            kline_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_TIMELINE_UNSUB_DELAY,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_quote_client_and_timeline_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
        ticker_unsub_delay: Duration,
        kline_unsub_delay: Duration,
        timeline_unsub_delay: Duration,
    ) -> Self {
        let persistence_path: PathBuf = persistence_path.into();
        Self {
            client: client.clone(),
            inner: Arc::new(Mutex::new(Inner {
                watchlist_snapshot: WatchlistSnapshot::empty(),
                watchlist_max_groups: 10,
                watchlist_bootstrap_mode: WatchlistBootstrapMode::CustomGroupsOnly,
                custom_group_cache_ttl: Duration::from_millis(30_000),
                ..Inner::default()
            })),
            min_subscription_duration,
            persistence_path: persistence_path.clone(),
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            ticker_unsub_delay,
            kline_unsub_delay,
            timeline_unsub_delay,
            us_industry_monitor: UsIndustryMonitor::new(),
            opend_status: Arc::new(Mutex::new(OpenDConnectionStatus::default())),
            watchlist_reorder_locks: Mutex::new(std::collections::HashMap::new()),
            watchlist_membership: Mutex::new(
                crate::daemon::watchlist_version::WatchlistMembershipPublication::new_process(),
            ),
            rate_limit_state: tokio::sync::Mutex::new(
                crate::daemon::rate_limit_state::RateLimitState::default(),
            ),
            request_timeline: tokio::sync::Mutex::new(
                crate::daemon::request_timeline::RequestTimeline::new(),
            ),
            #[cfg(test)]
            reorder_reconcile_barrier: std::sync::Mutex::new(None),
            static_metadata: Arc::new({
                let repository_config =
                    StaticMetadataRepositoryConfig::from_persistence_path(&persistence_path);
                OpenDStaticMetadataRepository::new(
                    client,
                    repository_config.cache_path,
                    repository_config.scope,
                )
            }),
        }
    }
}
