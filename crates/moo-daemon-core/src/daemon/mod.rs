pub(crate) mod cache;
pub(crate) mod fanout;
pub mod replay;

pub mod capabilities;
pub mod capability_adapters;
pub mod kline_cache;
pub mod lifecycle;
mod lifecycle_config;
mod lifecycle_socket;
pub mod opend_connection;
pub mod persistence;
pub(crate) mod rate_limit_state;
pub(crate) mod request_timeline;
pub(crate) mod rolling_3m;
pub mod runtime_policy;
pub use capabilities::{
    IndustryMarketCapability, StatusHealthCapability, WarmBootstrapCapability, WatchlistCapability,
};
mod runtime_policy_time;
pub mod runtime_state;
pub mod service;
mod service_client;
mod service_helpers;
mod service_types;
pub mod snapshot_cache;
mod snapshot_query;
pub mod static_metadata;
pub(super) mod static_metadata_mutation;
mod supervised_client;
mod view;
mod watchlist;
mod watchlist_cache;
mod watchlist_custom_groups;
mod watchlist_group_resolution;
mod watchlist_ignore;
mod watchlist_selection;
mod watchlist_validation;
pub mod watchlist_version;

pub use lifecycle::{
    load_persisted_subscriptions_for_startup, restore_persisted_subscriptions,
    run_basic_quote_unsub_drain_loop, run_kline_unsub_drain_loop, run_order_book_unsub_drain_loop,
    run_ticker_unsub_drain_loop, run_timeline_unsub_drain_loop, BasicQuotePolicyStats,
    DaemonDiagnosticsStatus, DaemonStats, DaemonStatus, KlinePolicyStats, OrderBookPolicyStats,
    StaticMetadataPersistenceStatus, TickerPolicyStats, TimelinePolicyStats,
};
pub use lifecycle_config::{
    BootstrapSource, DaemonRuntimeConfig, WatchlistBootstrapMode, WatchlistGroupSelection,
};
pub use lifecycle_socket::{cleanup_socket_path, prepare_socket_path};
pub use moo::opend::is_opend_rate_limit_error;
pub use moo_daemon_models::DaemonHello;
pub use moo_subscription_runtime::{BasicQuoteFeedPolicyState, FeedLeaseOwner, FeedLeaseTable};
pub use moo_subscription_runtime::{
    MarketDataFeed, PersistedSubscription, SubscriberId, SubscriptionKey, SubscriptionTable,
};
pub use opend_connection::{
    bounded_error, retry_delay, retry_delay_with_jitter, OpenDConnectionState,
    OpenDConnectionStatus, SupervisedOpendClient,
};
pub use runtime_state::{
    ensure_private_dir, now_unix_ms, read_pid_file, resolve_log_path, resolve_runtime_dir,
    runtime_paths, send_signal, verify_identity, write_file_private, write_pid_file,
    DaemonIdentity, DaemonLock, DaemonRuntimePaths, IdentityCheck, LockError, DEFAULT_SOCKET_PATH,
    LOCK_FILE, PID_FILE, STATUS_FILE,
};
pub use service::{
    DaemonEvent, DaemonQuoteClient, DaemonService, DaemonWatchlistClient, FeedOwnership,
    RefreshStatus, RefreshWatchlistDiff, RefreshWatchlistResult, StartupFeedAcquisitionResult,
    StartupFeedFailure, StartupFeedFailureKind, StartupFeedStatus, SubscriptionLease,
};
pub use snapshot_cache::SnapshotCache;
pub use view::{MAX_CANDLES_VIEW_LIMIT, MAX_TICKER_VIEW_LIMIT};
pub use watchlist::CustomGroupCache;
pub use watchlist_group_resolution::{
    resolve_watchlist_target_group, ValidatedWatchlistGroup, WatchlistGroupResolutionSource,
};
