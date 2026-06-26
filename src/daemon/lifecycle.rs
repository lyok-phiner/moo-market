use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use tokio::sync::watch;

use crate::{
    daemon::{DaemonService, PersistedSubscription},
    MooError, Security, SubType,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BootstrapSource {
    Watchlist,
    State,
    None,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistBootstrapMode {
    /// Read only custom groups (alias retained for compatibility).
    CustomGroups,
    /// Read only custom groups.
    #[default]
    CustomGroupsOnly,
    /// Read selected groups, validating they are custom groups.
    SelectedCustomGroups,
    /// Read only the "All" group (contains full watchlist).
    AllGroupOnly,
    /// Read groups specified in MOO_WATCHLIST_GROUPS or all groups.
    SelectedGroups,
    /// Read all groups (for diagnostic purposes).
    AllGroups,
    /// Disable watchlist bootstrap reads.
    None,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistGroupSelection {
    #[default]
    All,
    Names(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonRuntimeConfig {
    pub ipc_socket_path: PathBuf,
    pub subscription_state_path: PathBuf,
    pub log_level: String,
    pub bootstrap_source: BootstrapSource,
    pub watchlist_groups: WatchlistGroupSelection,
    pub watchlist_max_groups: usize,
    pub enable_watchlist_write: bool,
    pub watchlist_bootstrap_mode: WatchlistBootstrapMode,
    pub custom_group_cache_ttl_ms: u64,
    pub basic_quote_unsub_delay_ms: u64,
    pub basic_quote_unsub_drain_interval_ms: u64,
    pub order_book_unsub_delay_ms: u64,
    pub order_book_unsub_drain_interval_ms: u64,
    pub ticker_unsub_delay_ms: u64,
    pub ticker_unsub_drain_interval_ms: u64,
    pub kline_unsub_delay_ms: u64,
    pub kline_unsub_drain_interval_ms: u64,
    pub timeline_unsub_delay_ms: u64,
    pub timeline_unsub_drain_interval_ms: u64,
    /// Diagnostic-only: force startup feed acquisition to show Failed status.
    /// Must default to false and be scoped to startup feed only.
    pub startup_feed_force_fail: bool,
}

impl Default for DaemonRuntimeConfig {
    fn default() -> Self {
        Self {
            ipc_socket_path: PathBuf::from("/tmp/moo.sock"),
            subscription_state_path: PathBuf::from("data/subscriptions.json"),
            log_level: "info".to_string(),
            bootstrap_source: BootstrapSource::Watchlist,
            watchlist_groups: WatchlistGroupSelection::All,
            watchlist_max_groups: 10,
            enable_watchlist_write: false,
            watchlist_bootstrap_mode: WatchlistBootstrapMode::CustomGroupsOnly,
            custom_group_cache_ttl_ms: 30_000,
            basic_quote_unsub_delay_ms: Self::DEFAULT_BASIC_QUOTE_UNSUB_DELAY_MS,
            basic_quote_unsub_drain_interval_ms: Self::DEFAULT_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS,
            order_book_unsub_delay_ms: Self::DEFAULT_ORDER_BOOK_UNSUB_DELAY_MS,
            order_book_unsub_drain_interval_ms: Self::DEFAULT_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS,
            ticker_unsub_delay_ms: Self::DEFAULT_TICKER_UNSUB_DELAY_MS,
            ticker_unsub_drain_interval_ms: Self::DEFAULT_TICKER_UNSUB_DRAIN_INTERVAL_MS,
            kline_unsub_delay_ms: Self::DEFAULT_KLINE_UNSUB_DELAY_MS,
            kline_unsub_drain_interval_ms: Self::DEFAULT_KLINE_UNSUB_DRAIN_INTERVAL_MS,
            timeline_unsub_delay_ms: Self::DEFAULT_TIMELINE_UNSUB_DELAY_MS,
            timeline_unsub_drain_interval_ms: Self::DEFAULT_TIMELINE_UNSUB_DRAIN_INTERVAL_MS,
            startup_feed_force_fail: false,
        }
    }
}

impl DaemonRuntimeConfig {
    pub const IPC_SOCKET_PATH_ENV: &'static str = "MOO_IPC_SOCKET_PATH";
    pub const SUBSCRIPTION_STATE_PATH_ENV: &'static str = "MOO_SUBSCRIPTION_STATE_PATH";
    pub const LOG_LEVEL_ENV: &'static str = "MOO_LOG_LEVEL";
    pub const BOOTSTRAP_SOURCE_ENV: &'static str = "MOO_BOOTSTRAP_SOURCE";
    pub const WATCHLIST_GROUPS_ENV: &'static str = "MOO_WATCHLIST_GROUPS";
    pub const WATCHLIST_MAX_GROUPS_ENV: &'static str = "MOO_WATCHLIST_MAX_GROUPS";
    pub const ENABLE_WATCHLIST_WRITE_ENV: &'static str = "MOO_ENABLE_WATCHLIST_WRITE";
    pub const BOOTSTRAP_MODE_ENV: &'static str = "MOO_WATCHLIST_BOOTSTRAP_MODE";
    pub const CUSTOM_GROUP_CACHE_TTL_ENV: &'static str = "MOO_CUSTOM_GROUP_CACHE_TTL_MS";
    pub const BASIC_QUOTE_UNSUB_DELAY_ENV: &'static str = "MOO_BASIC_QUOTE_UNSUB_DELAY_MS";
    pub const DEFAULT_BASIC_QUOTE_UNSUB_DELAY_MS: u64 = 30_000;
    pub const DEFAULT_BASIC_QUOTE_UNSUB_DELAY: Duration =
        Duration::from_millis(Self::DEFAULT_BASIC_QUOTE_UNSUB_DELAY_MS);
    pub const BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_ENV: &'static str =
        "MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS";
    pub const DEFAULT_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS: u64 = 1_000;
    pub const ORDER_BOOK_UNSUB_DELAY_ENV: &'static str = "MOO_ORDER_BOOK_UNSUB_DELAY_MS";
    pub const DEFAULT_ORDER_BOOK_UNSUB_DELAY_MS: u64 = 30_000;
    pub const DEFAULT_ORDER_BOOK_UNSUB_DELAY: Duration =
        Duration::from_millis(Self::DEFAULT_ORDER_BOOK_UNSUB_DELAY_MS);
    pub const ORDER_BOOK_UNSUB_DRAIN_INTERVAL_ENV: &'static str =
        "MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS";
    pub const DEFAULT_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS: u64 = 1_000;
    pub const TICKER_UNSUB_DELAY_ENV: &'static str = "MOO_TICKER_UNSUB_DELAY_MS";
    pub const DEFAULT_TICKER_UNSUB_DELAY_MS: u64 = 30_000;
    pub const DEFAULT_TICKER_UNSUB_DELAY: Duration =
        Duration::from_millis(Self::DEFAULT_TICKER_UNSUB_DELAY_MS);
    pub const TICKER_UNSUB_DRAIN_INTERVAL_ENV: &'static str = "MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS";
    pub const DEFAULT_TICKER_UNSUB_DRAIN_INTERVAL_MS: u64 = 1_000;
    pub const KLINE_UNSUB_DELAY_ENV: &'static str = "MOO_KLINE_UNSUB_DELAY_MS";
    pub const DEFAULT_KLINE_UNSUB_DELAY_MS: u64 = 30_000;
    pub const DEFAULT_KLINE_UNSUB_DELAY: Duration =
        Duration::from_millis(Self::DEFAULT_KLINE_UNSUB_DELAY_MS);
    pub const KLINE_UNSUB_DRAIN_INTERVAL_ENV: &'static str = "MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS";
    pub const DEFAULT_KLINE_UNSUB_DRAIN_INTERVAL_MS: u64 = 1_000;
    pub const TIMELINE_UNSUB_DELAY_ENV: &'static str = "MOO_TIMELINE_UNSUB_DELAY_MS";
    pub const DEFAULT_TIMELINE_UNSUB_DELAY_MS: u64 = 30_000;
    pub const DEFAULT_TIMELINE_UNSUB_DELAY: Duration =
        Duration::from_millis(Self::DEFAULT_TIMELINE_UNSUB_DELAY_MS);
    pub const TIMELINE_UNSUB_DRAIN_INTERVAL_ENV: &'static str =
        "MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS";
    pub const DEFAULT_TIMELINE_UNSUB_DRAIN_INTERVAL_MS: u64 = 1_000;
    /// Diagnostic-only: force startup feed acquisition to show Failed status.
    /// Set to "1" or "true" to enable. Default disabled.
    pub const STARTUP_FEED_FORCE_FAIL_ENV: &'static str = "MOO_STARTUP_FEED_FORCE_FAIL";

    pub fn from_env() -> Result<Self, MooError> {
        let mut config = Self::default();
        if let Ok(path) = std::env::var(Self::IPC_SOCKET_PATH_ENV) {
            if path.trim().is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::IPC_SOCKET_PATH_ENV
                )));
            }
            config.ipc_socket_path = PathBuf::from(path);
        }
        if let Ok(path) = std::env::var(Self::SUBSCRIPTION_STATE_PATH_ENV) {
            if path.trim().is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::SUBSCRIPTION_STATE_PATH_ENV
                )));
            }
            config.subscription_state_path = PathBuf::from(path);
        }
        if let Ok(level) = std::env::var(Self::LOG_LEVEL_ENV).or_else(|_| std::env::var("RUST_LOG"))
        {
            if level.trim().is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::LOG_LEVEL_ENV
                )));
            }
            config.log_level = level;
        }
        if let Ok(source) = std::env::var(Self::BOOTSTRAP_SOURCE_ENV) {
            config.bootstrap_source = parse_bootstrap_source(&source)?;
        }
        if let Ok(groups) = std::env::var(Self::WATCHLIST_GROUPS_ENV) {
            config.watchlist_groups = parse_watchlist_groups(&groups)?;
        }
        if let Ok(max_groups) = std::env::var(Self::WATCHLIST_MAX_GROUPS_ENV) {
            config.watchlist_max_groups = max_groups.parse::<usize>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a positive integer: {err}",
                    Self::WATCHLIST_MAX_GROUPS_ENV
                ))
            })?;
            if config.watchlist_max_groups == 0 {
                return Err(MooError::InvalidConfig(format!(
                    "{} must be greater than zero",
                    Self::WATCHLIST_MAX_GROUPS_ENV
                )));
            }
        }
        if let Ok(enabled) = std::env::var(Self::ENABLE_WATCHLIST_WRITE_ENV) {
            config.enable_watchlist_write =
                parse_bool_env(Self::ENABLE_WATCHLIST_WRITE_ENV, &enabled)?;
        }
        if let Ok(mode) = std::env::var(Self::BOOTSTRAP_MODE_ENV) {
            config.watchlist_bootstrap_mode = parse_bootstrap_mode(&mode)?;
        }
        if let Ok(ttl_str) = std::env::var(Self::CUSTOM_GROUP_CACHE_TTL_ENV) {
            config.custom_group_cache_ttl_ms = ttl_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a non-negative integer (milliseconds): {err}",
                    Self::CUSTOM_GROUP_CACHE_TTL_ENV
                ))
            })?;
        }
        if let Ok(delay_str) = std::env::var(Self::BASIC_QUOTE_UNSUB_DELAY_ENV) {
            config.basic_quote_unsub_delay_ms = delay_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a non-negative integer (milliseconds): {err}",
                    Self::BASIC_QUOTE_UNSUB_DELAY_ENV
                ))
            })?;
        }
        if let Ok(interval_str) = std::env::var(Self::BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_ENV) {
            config.basic_quote_unsub_drain_interval_ms =
                interval_str.parse::<u64>().map_err(|err| {
                    MooError::InvalidConfig(format!(
                        "{} must be a positive integer (milliseconds): {err}",
                        Self::BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_ENV
                    ))
                })?;
            if config.basic_quote_unsub_drain_interval_ms == 0 {
                return Err(MooError::InvalidConfig(format!(
                    "{} must be greater than zero",
                    Self::BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_ENV
                )));
            }
        }
        if let Ok(delay_str) = std::env::var(Self::ORDER_BOOK_UNSUB_DELAY_ENV) {
            config.order_book_unsub_delay_ms = delay_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a non-negative integer (milliseconds): {err}",
                    Self::ORDER_BOOK_UNSUB_DELAY_ENV
                ))
            })?;
        }
        if let Ok(interval_str) = std::env::var(Self::ORDER_BOOK_UNSUB_DRAIN_INTERVAL_ENV) {
            config.order_book_unsub_drain_interval_ms =
                interval_str.parse::<u64>().map_err(|err| {
                    MooError::InvalidConfig(format!(
                        "{} must be a positive integer (milliseconds): {err}",
                        Self::ORDER_BOOK_UNSUB_DRAIN_INTERVAL_ENV
                    ))
                })?;
            if config.order_book_unsub_drain_interval_ms == 0 {
                return Err(MooError::InvalidConfig(format!(
                    "{} must be greater than zero",
                    Self::ORDER_BOOK_UNSUB_DRAIN_INTERVAL_ENV
                )));
            }
        }
        if let Ok(delay_str) = std::env::var(Self::TICKER_UNSUB_DELAY_ENV) {
            config.ticker_unsub_delay_ms = delay_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a non-negative integer (milliseconds): {err}",
                    Self::TICKER_UNSUB_DELAY_ENV
                ))
            })?;
        }
        if let Ok(interval_str) = std::env::var(Self::TICKER_UNSUB_DRAIN_INTERVAL_ENV) {
            config.ticker_unsub_drain_interval_ms = interval_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a positive integer (milliseconds): {err}",
                    Self::TICKER_UNSUB_DRAIN_INTERVAL_ENV
                ))
            })?;
            if config.ticker_unsub_drain_interval_ms == 0 {
                return Err(MooError::InvalidConfig(format!(
                    "{} must be greater than zero",
                    Self::TICKER_UNSUB_DRAIN_INTERVAL_ENV
                )));
            }
        }
        if let Ok(delay_str) = std::env::var(Self::KLINE_UNSUB_DELAY_ENV) {
            config.kline_unsub_delay_ms = delay_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a non-negative integer (milliseconds): {err}",
                    Self::KLINE_UNSUB_DELAY_ENV
                ))
            })?;
        }
        if let Ok(interval_str) = std::env::var(Self::KLINE_UNSUB_DRAIN_INTERVAL_ENV) {
            config.kline_unsub_drain_interval_ms = interval_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a positive integer (milliseconds): {err}",
                    Self::KLINE_UNSUB_DRAIN_INTERVAL_ENV
                ))
            })?;
            if config.kline_unsub_drain_interval_ms == 0 {
                return Err(MooError::InvalidConfig(format!(
                    "{} must be greater than zero",
                    Self::KLINE_UNSUB_DRAIN_INTERVAL_ENV
                )));
            }
        }
        if let Ok(delay_str) = std::env::var(Self::TIMELINE_UNSUB_DELAY_ENV) {
            config.timeline_unsub_delay_ms = delay_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a non-negative integer (milliseconds): {err}",
                    Self::TIMELINE_UNSUB_DELAY_ENV
                ))
            })?;
        }
        if let Ok(interval_str) = std::env::var(Self::TIMELINE_UNSUB_DRAIN_INTERVAL_ENV) {
            config.timeline_unsub_drain_interval_ms =
                interval_str.parse::<u64>().map_err(|err| {
                    MooError::InvalidConfig(format!(
                        "{} must be a positive integer (milliseconds): {err}",
                        Self::TIMELINE_UNSUB_DRAIN_INTERVAL_ENV
                    ))
                })?;
            if config.timeline_unsub_drain_interval_ms == 0 {
                return Err(MooError::InvalidConfig(format!(
                    "{} must be greater than zero",
                    Self::TIMELINE_UNSUB_DRAIN_INTERVAL_ENV
                )));
            }
        }
        if let Ok(force) = std::env::var(Self::STARTUP_FEED_FORCE_FAIL_ENV) {
            config.startup_feed_force_fail =
                parse_bool_env(Self::STARTUP_FEED_FORCE_FAIL_ENV, &force)?;
        }
        Ok(config)
    }
}

fn parse_bootstrap_source(value: &str) -> Result<BootstrapSource, MooError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "watchlist" => Ok(BootstrapSource::Watchlist),
        "state" => Ok(BootstrapSource::State),
        "none" => Ok(BootstrapSource::None),
        other => Err(MooError::InvalidConfig(format!(
            "{} must be watchlist, state, or none; got {other}",
            DaemonRuntimeConfig::BOOTSTRAP_SOURCE_ENV
        ))),
    }
}

fn parse_watchlist_groups(value: &str) -> Result<WatchlistGroupSelection, MooError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(MooError::InvalidConfig(format!(
            "{} is empty",
            DaemonRuntimeConfig::WATCHLIST_GROUPS_ENV
        )));
    }
    if trimmed.eq_ignore_ascii_case("all") {
        return Ok(WatchlistGroupSelection::All);
    }
    let names = trimmed
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if names.is_empty() {
        return Err(MooError::InvalidConfig(format!(
            "{} must be all or a comma-separated list",
            DaemonRuntimeConfig::WATCHLIST_GROUPS_ENV
        )));
    }
    Ok(WatchlistGroupSelection::Names(names))
}

fn parse_bootstrap_mode(value: &str) -> Result<WatchlistBootstrapMode, MooError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "all_group_only" => Ok(WatchlistBootstrapMode::AllGroupOnly),
        "selected_groups" => Ok(WatchlistBootstrapMode::SelectedGroups),
        "custom_groups" => Ok(WatchlistBootstrapMode::CustomGroups),
        "custom_groups_only" => Ok(WatchlistBootstrapMode::CustomGroupsOnly),
        "selected_custom_groups" => Ok(WatchlistBootstrapMode::SelectedCustomGroups),
        "all_groups" => Ok(WatchlistBootstrapMode::AllGroups),
        "none" => Ok(WatchlistBootstrapMode::None),
        other => Err(MooError::InvalidConfig(format!(
            "{} must be all_group_only, selected_groups, custom_groups, custom_groups_only, selected_custom_groups, all_groups, or none; got {other}",
            DaemonRuntimeConfig::BOOTSTRAP_MODE_ENV
        ))),
    }
}

fn parse_bool_env(name: &str, value: &str) -> Result<bool, MooError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        other => Err(MooError::InvalidConfig(format!(
            "{name} must be true, false, 1, or 0; got {other}"
        ))),
    }
}

pub async fn run_basic_quote_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!(
            "BasicQuote delayed unsubscribe drain loop interval is zero; loop not started"
        );
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("BasicQuote delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_basic_quote_unsubscribes().await;
            }
        }
    }
}

pub async fn run_order_book_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!(
            "OrderBook delayed unsubscribe drain loop interval is zero; loop not started"
        );
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("OrderBook delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_order_book_unsubscribes().await;
            }
        }
    }
}

pub async fn run_ticker_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!("Ticker delayed unsubscribe drain loop interval is zero; loop not started");
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("Ticker delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_ticker_unsubscribes().await;
            }
        }
    }
}

pub async fn run_kline_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!("Kline delayed unsubscribe drain loop interval is zero; loop not started");
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("Kline delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_kline_unsubscribes().await;
            }
        }
    }
}

pub async fn run_timeline_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!(
            "Timeline delayed unsubscribe drain loop interval is zero; loop not started"
        );
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("Timeline delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_timeline_unsubscribes().await;
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BasicQuotePolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub opend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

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

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrderBookPolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl OrderBookPolicyStats {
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
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TickerPolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl TickerPolicyStats {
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
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KlinePolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub active_symbol_period_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl KlinePolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        active_symbol_period_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            active_symbol_period_count,
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimelinePolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl TimelinePolicyStats {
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
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStatus {
    pub stats: crate::daemon::DaemonStats,
    pub subscriber_count: usize,
    pub subscription_count: usize,
    pub pending_unsubscribe_count: usize,
    pub basic_quote_policy: BasicQuotePolicyStats,
    pub order_book_policy: OrderBookPolicyStats,
    pub ticker_policy: TickerPolicyStats,
    pub kline_policy: KlinePolicyStats,
    pub timeline_policy: TimelinePolicyStats,
    /// Startup feed acquisition status.
    pub startup_feed: crate::daemon::service::StartupFeedStatus,
    /// Diagnostic/override flags for operational safety visibility.
    pub diagnostics: DaemonDiagnosticsStatus,
    /// Most recent runtime watchlist refresh result.
    pub last_refresh: crate::daemon::service::RefreshStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonDiagnosticsStatus {
    /// Whether MOO_STARTUP_FEED_FORCE_FAIL was enabled at startup.
    pub startup_feed_force_fail: bool,
}

pub fn prepare_socket_path(path: impl AsRef<Path>) -> Result<(), MooError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            MooError::Internal(format!(
                "failed to create IPC socket parent {}: {err}",
                parent.display()
            ))
        })?;
    }
    if !path.exists() {
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|err| {
        MooError::Internal(format!(
            "failed to inspect existing IPC socket path {}: {err}",
            path.display()
        ))
    })?;
    if is_socket_file(&metadata) {
        std::fs::remove_file(path).map_err(|err| {
            MooError::Internal(format!(
                "failed to remove stale IPC socket {}: {err}",
                path.display()
            ))
        })?;
        Ok(())
    } else {
        Err(MooError::InvalidConfig(format!(
            "IPC socket path {} exists and is not a Unix socket; refusing to delete it",
            path.display()
        )))
    }
}

pub fn cleanup_socket_path(path: impl AsRef<Path>) -> Result<(), MooError> {
    let path = path.as_ref();
    if !path.exists() {
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|err| {
        MooError::Internal(format!(
            "failed to inspect IPC socket path {} during cleanup: {err}",
            path.display()
        ))
    })?;
    if is_socket_file(&metadata) {
        std::fs::remove_file(path).map_err(|err| {
            MooError::Internal(format!(
                "failed to cleanup IPC socket {}: {err}",
                path.display()
            ))
        })?;
    }
    Ok(())
}

#[cfg(unix)]
fn is_socket_file(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt;
    metadata.file_type().is_socket()
}

#[cfg(not(unix))]
fn is_socket_file(_metadata: &std::fs::Metadata) -> bool {
    false
}

pub fn load_persisted_subscriptions_for_startup(
    path: impl AsRef<Path>,
) -> Result<Vec<PersistedSubscription>, MooError> {
    DaemonService::load_persisted_subscriptions(path)
}

pub async fn restore_persisted_subscriptions(
    service: &DaemonService,
    entries: Vec<PersistedSubscription>,
) -> Result<(), MooError> {
    let interests = entries
        .into_iter()
        .map(|entry| (entry.security, entry.sub_type))
        .collect::<Vec<(Security, SubType)>>();
    service.restore_global_subscriptions(interests).await
}
