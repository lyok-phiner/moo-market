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

use crate::{
    api::{
        GetCandlesResult, GetTickerResult, KlinePeriod, MooClient, OrderBookSnapshot, Security,
        TimelineRepository, TimelineService, WatchlistSnapshot,
    },
    daemon::{
        feed_lease::FeedLeaseTable,
        kline_cache::KlineCache,
        lifecycle_config::{WatchlistBootstrapMode, WatchlistGroupSelection},
        snapshot_cache::SnapshotCache,
        subscription_table::{SubscriberId, SubscriptionKey, SubscriptionTable},
        watchlist::CustomGroupCache,
        watchlist_cache::GroupMembershipCacheEntry,
        DaemonStats,
    },
};
use moo_daemon_models::IpcEvent;

use super::{
    us_industry_monitor::UsIndustryMonitor, DaemonEvent, DaemonQuoteClient, RefreshStatus,
    StartupFeedStatus,
};
use crate::daemon::OpenDConnectionStatus;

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
    pub(super) watchlist_reorder_lock: Mutex<()>,
    pub(super) watchlist_membership:
        Mutex<crate::daemon::watchlist_version::WatchlistMembershipPublication>,
    /// Per-group rate-limit state with retry eligibility timing.
    pub(super) rate_limit_state:
        tokio::sync::Mutex<crate::daemon::rate_limit_state::RateLimitState>,
    /// Structured request timeline for 3213/3222 requests.
    pub(super) request_timeline:
        tokio::sync::Mutex<crate::daemon::request_timeline::RequestTimeline>,
}

impl Default for Inner {
    fn default() -> Self {
        let (event_tx, _) = tokio::sync::broadcast::channel(256);
        Self {
            event_broadcast: event_tx,
            table: SubscriptionTable::default(),
            snapshots: SnapshotCache::default(),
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
            timeline_repository: TimelineRepository::default(),
            product_timeline_registry: moo_domain::CanonicalProductRegistry::default(),
            product_timeline_cache: moo_domain::CanonicalProductCache::new(512),
            resident_session_cache: moo_domain::ResidentSessionCache::new(4_096),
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
    pub sub_type: crate::api::SubType,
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
    pub(super) subscriber_senders: HashMap<SubscriberId, mpsc::Sender<DaemonEvent>>,
    pub(super) event_broadcast: tokio::sync::broadcast::Sender<IpcEvent>,
    pub(super) restored_subscriptions: HashSet<SubscriptionKey>,
    pub(super) subscribed_at: HashMap<SubscriptionKey, Instant>,
    pub(super) pending_unsubscribes: HashMap<SubscriptionKey, JoinHandle<()>>,
    pub(super) push_router_started: bool,
    pub(super) next_subscriber_id: u64,
    pub(super) stats: DaemonStats,
    pub(super) watchlist_snapshot: WatchlistSnapshot,
    pub(super) watchlist_group: Option<crate::WatchlistGroupName>,
    pub(super) watchlist_group_config: Option<crate::WatchlistGroupName>,
    pub(super) watchlist_groups: WatchlistGroupSelection,
    pub(super) watchlist_max_groups: usize,
    pub(super) watchlist_bootstrap_mode: WatchlistBootstrapMode,
    pub(super) custom_group_cache: Option<CustomGroupCache>,
    pub(super) custom_group_membership_cache: HashMap<String, GroupMembershipCacheEntry>,
    pub(super) custom_group_cache_ttl: Duration,
    pub(super) feed_leases: FeedLeaseTable,
    pub(super) order_books: HashMap<Security, OrderBookSnapshot>,
    pub(super) ticker_cache: HashMap<Security, GetTickerResult>,
    pub(super) candles_cache: HashMap<(Security, KlinePeriod), GetCandlesResult>,
    pub(super) kline_cache: KlineCache,
    pub(super) timeline_repository: TimelineRepository,
    /// 000R.4: opt-in validation mirror only. Legacy repository remains the
    /// sole runtime authority until a later cache-ownership migration.
    pub(super) product_timeline_registry: moo_domain::CanonicalProductRegistry,
    pub(super) product_timeline_cache:
        moo_domain::CanonicalProductCache<moo_domain::CanonicalProductPayload>,
    /// S4 strict dual-run resident cache; legacy stores remain authority.
    pub(super) resident_session_cache:
        moo_domain::ResidentSessionCache<moo_domain::CanonicalProductPayload>,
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
    pub(super) previous_refresh_universe: std::collections::HashSet<crate::Security>,
    /// Diagnostic override flags for operational safety visibility.
    pub(super) diagnostics: crate::daemon::DaemonDiagnosticsStatus,
    /// Per-security feed ownership labels.
    pub(super) subscription_records: HashMap<SubscriptionLifecycleKey, SubscriptionRecord>,
    pub(super) feed_owners: std::collections::HashMap<
        crate::Security,
        std::collections::HashSet<crate::daemon::service::FeedOwnership>,
    >,
}

impl DaemonService {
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
        Self {
            client,
            inner: Arc::new(Mutex::new(Inner {
                watchlist_snapshot: WatchlistSnapshot::empty(),
                watchlist_max_groups: 10,
                watchlist_bootstrap_mode: WatchlistBootstrapMode::CustomGroupsOnly,
                custom_group_cache_ttl: Duration::from_millis(30_000),
                ..Inner::default()
            })),
            min_subscription_duration,
            persistence_path: persistence_path.into(),
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            ticker_unsub_delay,
            kline_unsub_delay,
            timeline_unsub_delay,
            us_industry_monitor: UsIndustryMonitor::new(),
            opend_status: Arc::new(Mutex::new(OpenDConnectionStatus::default())),
            watchlist_reorder_lock: Mutex::new(()),
            watchlist_membership: Mutex::new(
                crate::daemon::watchlist_version::WatchlistMembershipPublication::new_process(),
            ),
            rate_limit_state: tokio::sync::Mutex::new(
                crate::daemon::rate_limit_state::RateLimitState::default(),
            ),
            request_timeline: tokio::sync::Mutex::new(
                crate::daemon::request_timeline::RequestTimeline::new(),
            ),
        }
    }
}
