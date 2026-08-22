//! Data-only daemon lifecycle and operational status models.

use std::time::SystemTime;

mod warm_bootstrap;
pub use warm_bootstrap::WarmBootstrapSnapshot;

/// P196 — typed identity namespace for one static metadata authority/cache.
///
/// This is a strongly-typed cache boundary, not a display label, watchlist
/// group, market, environment alone, or account number alone. It names the
/// single profile whose custom-group metadata the repository owns.
///
/// Serde is `transparent` so an on-disk L2 `"scope": "default"` remains byte
/// compatible with the existing representation; no migration is required.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct StaticMetadataScope(String);

impl StaticMetadataScope {
    /// Explicit single-profile constructor. Always valid; canonical value is
    /// `"default"`.
    pub fn default_profile() -> Self {
        Self("default".to_string())
    }

    /// Parse a generic scope string with explicit validation. Currently the
    /// only non-empty guard is applied; future canonicalization belongs to the
    /// multi-profile design.
    pub fn parse(value: impl Into<String>) -> Result<Self, String> {
        let value = value.into();
        if value.is_empty() {
            return Err("static metadata scope must not be empty".to_string());
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for StaticMetadataScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<StaticMetadataScope> for String {
    fn from(scope: StaticMetadataScope) -> Self {
        scope.0
    }
}

pub use moo_domain::{
    CandlesView, MarketDataView, MarketDataViewEntry, MarketDataViewError, OrderBookView,
    SymbolView, TickerView, TimelineView, WatchlistGroupsView, WatchlistItem,
    WatchlistMarketDataView, WatchlistModifyOperation, WatchlistMutationFence, WatchlistSnapshot,
    WatchlistView,
};
pub use moo_rate_limit::RateLimitStatus;
pub use moo_service_contracts::{FeedOwnership, RefreshWatchlistDiff};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistResult {
    pub gating: StartupFeedAcquisitionResult,
    pub diff: RefreshWatchlistDiff,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonHello {
    pub protocol_major: u16,
    pub protocol_minor: u16,
    pub schema_versions: Vec<String>,
    pub capabilities: Vec<String>,
    pub build_version: String,
    pub build_commit: String,
    pub build_timestamp: String,
    pub build_identity: String,
}

impl Default for DaemonHello {
    fn default() -> Self {
        Self {
            protocol_major: 1,
            protocol_minor: 0,
            schema_versions: Vec::new(),
            capabilities: Vec::new(),
            build_version: String::new(),
            build_commit: String::new(),
            build_timestamp: String::new(),
            build_identity: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonDiagnosticsStatus {
    pub process_id: u32,
    pub build_commit: String,
    pub build_timestamp: String,
    #[serde(default)]
    pub hello: DaemonHello,
    pub ipc_socket_path: String,
    pub opend_host: String,
    pub opend_port: u16,
    pub configured_watchlist_group: Option<moo_domain::WatchlistGroupName>,
    pub config_path: Option<String>,
    pub startup_feed_force_fail: bool,
    pub core_symbols: Vec<moo_domain::Security>,
    pub watchlist_group_configured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketSessionState {
    Open,
    Closed,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketSessionDecisionSource {
    OpenD,
    PolicyFallback,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedAction {
    SubscribeBasic,
    SkipClosed,
    SkipUnknown,
    SkipAutoSubscribe,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedDecision {
    pub security: moo_domain::Security,
    pub state: MarketSessionState,
    pub source: MarketSessionDecisionSource,
    pub action: StartupFeedAction,
    pub reason: String,
    pub raw_state: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedAcquisitionResult {
    pub total_candidates: usize,
    pub watchlist_candidates: usize,
    pub restored_candidates: usize,
    pub open: usize,
    pub closed: usize,
    pub unknown: usize,
    pub fallback: usize,
    pub subscribed: usize,
    pub skipped: usize,
    pub decisions: Vec<StartupFeedDecision>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedFailureKind {
    RuntimeError,
    DiagnosticForceFail,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedFailure {
    pub kind: StartupFeedFailureKind,
    pub message: String,
    pub previous_result_present: bool,
    pub failed_at_unix_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum StartupFeedStatus {
    NotRun,
    Success(StartupFeedAcquisitionResult),
    Failed(StartupFeedFailure),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum RefreshStatus {
    NotRun,
    Success(RefreshWatchlistResult),
    Failed(StartupFeedFailure),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StaticMetadataPersistenceStatus {
    pub healthy: bool,
    /// Current L1 / runtime revision.
    pub runtime_revision: u64,
    /// Last revision known to be persisted to L2 (may be stale after a
    /// persist failure). `None` = unknown.
    pub persisted_revision: Option<u64>,
    pub last_success_at: Option<String>,
    pub last_failure_at: Option<String>,
    /// Safe category, never a raw path/payload.
    pub failure_kind: Option<String>,
}
impl Default for StaticMetadataPersistenceStatus {
    /// Neutral default: no recorded failure ⇒ healthy.
    fn default() -> Self {
        Self {
            healthy: true,
            runtime_revision: 0,
            persisted_revision: None,
            last_success_at: None,
            last_failure_at: None,
            failure_kind: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStatus {
    #[serde(default)]
    pub opend: OpenDConnectionStatus,
    pub stats: DaemonStats,
    pub subscriber_count: usize,
    pub subscription_count: usize,
    pub pending_unsubscribe_count: usize,
    pub basic_quote_policy: BasicQuotePolicyStats,
    pub order_book_policy: OrderBookPolicyStats,
    pub ticker_policy: TickerPolicyStats,
    pub kline_policy: KlinePolicyStats,
    pub timeline_policy: TimelinePolicyStats,
    pub startup_feed: StartupFeedStatus,
    pub diagnostics: DaemonDiagnosticsStatus,
    pub last_refresh: RefreshStatus,
    pub rate_limit_status: Vec<RateLimitStatus>,
    /// P194: daemon-owned static metadata repository is in
    /// `ReadyButRefreshRequired` (last-good served, but external OpenD truth
    /// may have diverged and explicit F5 refresh is required).
    #[serde(default)]
    pub static_metadata_stale: bool,
    /// P195: L2 persistence health and revision diagnostics, independent of
    /// `static_metadata_stale`.
    #[serde(default)]
    pub static_metadata_persistence: StaticMetadataPersistenceStatus,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum IpcEvent {
    StatusChanged(DaemonStatus),
    SymbolViewUpdated(SymbolView),
    OrderBookViewUpdated(OrderBookView),
    TickerViewUpdated(TickerView),
    CandlesViewUpdated(CandlesView),
    CanonicalCandleSnapshot(moo_domain::CanonicalCandleSnapshot),
    CanonicalCandleUpdate(moo_domain::CanonicalCandleUpdate),
    TimelineViewUpdated(TimelineView),
    TimelineSnapshotUpdated(moo_domain::TimelineSnapshot),
    TimelineReplacement(moo_domain::TimelineSnapshot),
    TimelineStatus(moo_domain::TimelineStatusUpdate),
    TimelineResetRequired(moo_domain::TimelineResetRequired),
    TimelineSnapshotUpdatedByKey(moo_domain::TimelineKeySnapshot),
    TimelineReplacementByKey(moo_domain::TimelineKeySnapshot),
    TimelineStatusByKey(moo_domain::TimelineKeyStatusUpdate),
    TimelineResetRequiredByKey(moo_domain::TimelineKeyResetRequired),
    Heartbeat { unix_ms: i64 },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStats {
    pub opend_subscribe_requests: u64,
    pub opend_unsubscribe_requests: u64,
    pub opend_get_basic_quote_requests: u64,
    /// Requests that arrived while the same feed/subscription was already
    /// active or in flight. This is a workload counter, not an OpenD call.
    pub subscription_noops: u64,
    /// Concurrent callers that joined an existing subscription attempt.
    pub subscription_coalesced: u64,
    /// Total IPC request messages observed by the daemon.
    pub ipc_requests_total: u64,
    /// Total IPC event publications observed by the daemon.
    pub ipc_events_published: u64,
    /// Opt-in Product Cache dual-run mirror writes accepted beside legacy cache.
    pub product_cache_mirror_applied: u64,
    /// Opt-in Product Cache dual-run mirror writes that were no-op/rejected.
    pub product_cache_mirror_non_applied: u64,
    /// Feature-gated R8 Product cache shadow lookup attempts.
    pub product_cache_shadow_reads: u64,
    /// Shadow lookup envelope exactly matched the legacy timeline snapshot.
    pub product_cache_shadow_equivalent: u64,
    /// Shadow lookup was absent or did not contain a timeline payload.
    pub product_cache_shadow_misses: u64,
    /// Shadow payload/revision differed; legacy result was still returned.
    pub product_cache_shadow_mismatches: u64,
    /// Total Product shadow lookup latency in microseconds.
    pub product_cache_shadow_latency_us_total: u64,
    /// Feature-gated R9 Product cache read-owner pilot lookup attempts.
    pub product_cache_read_owner_attempts: u64,
    /// Product cache was an exact eligible read owner for the legacy timeline.
    pub product_cache_read_owner_hits: u64,
    /// Pilot fell back to legacy due to absent/stale/invalid Product data.
    pub product_cache_read_owner_fallbacks: u64,
    /// Pilot found Product data but rejected it for revision/date/payload mismatch.
    pub product_cache_read_owner_mismatches: u64,
    /// Total Product read-owner pilot selection latency in microseconds.
    pub product_cache_read_owner_latency_us_total: u64,
    /// S2 capability-gated warm bootstrap attempts/successes/fallbacks.
    pub warm_bootstrap_attempts: u64,
    pub warm_bootstrap_successes: u64,
    pub warm_bootstrap_fallbacks: u64,
    pub warm_bootstrap_products_received: u64,
    pub warm_bootstrap_payload_bytes: u64,
    pub warm_bootstrap_latency_us: u64,
    pub warm_bootstrap_legacy_requests_avoided: u64,
    pub warm_bootstrap_opend_requests_avoided: u64,
}

macro_rules! policy_stats {
    ($name:ident { $($field:ident : $ty:ty),+ $(,)? }) => {
        #[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub struct $name { $(pub $field: $ty),+ }
    };
}

policy_stats!(BasicQuotePolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    opend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
impl BasicQuotePolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            opend_subscribed_count: backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
    pub fn backend_subscribed_count(&self) -> usize {
        self.opend_subscribed_count
    }
}
policy_stats!(OrderBookPolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
policy_stats!(TickerPolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
policy_stats!(TimelinePolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
policy_stats!(KlinePolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    active_symbol_period_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OpenDConnectionState {
    #[default]
    Disconnected,
    Connecting {
        attempt: u32,
    },
    Backoff {
        attempt: u32,
        retry_at: SystemTime,
        last_error: String,
    },
    Ready {
        server_version: Option<String>,
        protocol_version: Option<i32>,
        connected_at: SystemTime,
    },
    ShuttingDown,
}
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpenDConnectionStatus {
    pub state: OpenDConnectionState,
    pub generation: u64,
}
