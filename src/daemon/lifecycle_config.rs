use std::{path::PathBuf, time::Duration};

use crate::MooError;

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
    pub watchlist_bootstrap_mode: WatchlistBootstrapMode,
    pub watchlist_group: Option<crate::WatchlistGroupName>,
    pub etf_group_name: String,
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
            watchlist_bootstrap_mode: WatchlistBootstrapMode::CustomGroupsOnly,
            watchlist_group: None,
            etf_group_name: "ETF".to_string(),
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
    pub const BOOTSTRAP_MODE_ENV: &'static str = "MOO_WATCHLIST_BOOTSTRAP_MODE";
    pub const CUSTOM_GROUP_CACHE_TTL_ENV: &'static str = "MOO_CUSTOM_GROUP_CACHE_TTL_MS";
    pub const ETF_GROUP_NAME_ENV: &'static str = "MOO_ETF_GROUP_NAME";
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
    /// Diagnostic-only: force startup feed to show Failed (set to "true").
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
        if let Ok(mode) = std::env::var(Self::BOOTSTRAP_MODE_ENV) {
            config.watchlist_bootstrap_mode = parse_bootstrap_mode(&mode)?;
        }
        if let Ok(value) = std::env::var(Self::ETF_GROUP_NAME_ENV) {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::ETF_GROUP_NAME_ENV
                )));
            }
            config.etf_group_name = trimmed.to_string();
        }
        if let Ok(ttl_str) = std::env::var(Self::CUSTOM_GROUP_CACHE_TTL_ENV) {
            config.custom_group_cache_ttl_ms = ttl_str.parse::<u64>().map_err(|err| {
                MooError::InvalidConfig(format!(
                    "{} must be a non-negative integer (milliseconds): {err}",
                    Self::CUSTOM_GROUP_CACHE_TTL_ENV
                ))
            })?;
        }
        if let Ok(value) = std::env::var("MOO_WATCHLIST_GROUP") {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    "MOO_WATCHLIST_GROUP"
                )));
            }
            config.watchlist_group =
                Some(crate::WatchlistGroupName::new(trimmed).map_err(|_| {
                    MooError::InvalidConfig(format!("{} not valid", "MOO_WATCHLIST_GROUP"))
                })?);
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
