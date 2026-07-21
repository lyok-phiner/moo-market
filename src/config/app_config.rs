use std::collections::BTreeMap;

use crate::{Market, MooError, Security};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
pub const DEFAULT_CORE_SYMBOLS: &str = "US.SPY,US.QQQ,US.IWM,US.IWB";
/// Root configuration model for the moo project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    #[serde(default)]
    pub daemon: DaemonConfig,
    #[serde(default)]
    pub market_data: MarketDataConfig,
    #[serde(default)]
    pub indicators: IndicatorsConfig,
    #[serde(default)]
    pub tui: TuiConfig,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct IndicatorsConfig {
    #[serde(default)]
    pub relative_strength: RelativeStrengthIndicatorConfig,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelativeStrengthIndicatorConfig {
    #[serde(default = "default_rs_benchmark")]
    pub benchmark: String,
    /// Optional explicit per-subject benchmark overrides.
    /// TOML: [indicators.relative_strength.benchmark_overrides]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_overrides: Option<BTreeMap<String, String>>,
}
impl Default for RelativeStrengthIndicatorConfig {
    fn default() -> Self {
        Self {
            benchmark: default_rs_benchmark(),
            benchmark_overrides: None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TuiConfig {
    /// Deprecated and inert. Retained only so older config files deserialize.
    #[serde(default, rename = "theme", skip_serializing)]
    pub deprecated_theme: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DaemonConfig {
    #[serde(default = "default_opend_host")]
    pub opend_host: String,
    #[serde(default = "default_opend_port")]
    pub opend_port: u16,
    /// IPC socket path (env: MOO_IPC_SOCKET_PATH)
    #[serde(default = "default_ipc_socket_path")]
    pub ipc_socket_path: PathBuf,
    #[serde(default)]
    pub watchlist_group: Option<String>,
    /// Subscription state path (env: MOO_SUBSCRIPTION_STATE_PATH)
    #[serde(default = "default_subscription_state_path")]
    pub subscription_state_path: PathBuf,
    /// OpenD connection timeout in ms (env: MOO_CONNECT_TIMEOUT_MS)
    #[serde(default = "default_connect_timeout_ms")]
    pub connect_timeout_ms: u64,
    /// OpenD request timeout in ms (env: MOO_REQUEST_TIMEOUT_MS)
    #[serde(default = "default_request_timeout_ms")]
    pub request_timeout_ms: u64,
    /// Log level (env: MOO_LOG_LEVEL or RUST_LOG)
    #[serde(default = "default_log_level")]
    pub log_level: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketDataConfig {
    /// Always-subscribed core symbols (env: MOO_CORE_SYMBOLS).
    /// Comma-separated market-qualified symbols: "US.SPY,US.QQQ,..."
    #[serde(default = "default_core_symbols")]
    pub core_symbols: Vec<String>,
}
impl Default for MarketDataConfig {
    fn default() -> Self {
        Self {
            core_symbols: default_core_symbols(),
        }
    }
}
impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            opend_host: default_opend_host(),
            opend_port: default_opend_port(),
            ipc_socket_path: default_ipc_socket_path(),
            watchlist_group: None,
            subscription_state_path: default_subscription_state_path(),
            connect_timeout_ms: default_connect_timeout_ms(),
            request_timeout_ms: default_request_timeout_ms(),
            log_level: default_log_level(),
        }
    }
}
fn default_rs_benchmark() -> String {
    "US.QQQ".to_string()
}
fn default_core_symbols() -> Vec<String> {
    DEFAULT_CORE_SYMBOLS
        .split(',')
        .map(|s| s.to_string())
        .collect()
}
fn default_opend_host() -> String {
    "127.0.0.1".to_string()
}
fn default_opend_port() -> u16 {
    11111
}
fn default_ipc_socket_path() -> PathBuf {
    PathBuf::from("/tmp/moo.sock")
}
fn default_subscription_state_path() -> PathBuf {
    PathBuf::from("data/subscriptions.json")
}
fn default_connect_timeout_ms() -> u64 {
    5_000
}
fn default_request_timeout_ms() -> u64 {
    10_000
}
fn default_log_level() -> String {
    "info".to_string()
}
pub const MOO_CONFIG_PATH_ENV: &str = "MOO_CONFIG_PATH";
pub const DEFAULT_CONFIG_PATH: &str = "config/moo.toml";
/// Resolve the config file path.
#[allow(clippy::needless_return)]
pub fn resolve_config_path() -> Result<Option<PathBuf>, MooError> {
    if let Ok(path) = std::env::var(MOO_CONFIG_PATH_ENV) {
        let p = PathBuf::from(path);
        if p.exists() {
            Ok(Some(p))
        } else {
            return Err(MooError::InvalidConfig(format!(
                "explicit config path {MOO_CONFIG_PATH_ENV}={} does not exist",
                p.display()
            )));
        }
    } else {
        let default = PathBuf::from(DEFAULT_CONFIG_PATH);
        if default.exists() {
            Ok(Some(default))
        } else {
            Ok(None)
        }
    }
}
#[derive(Debug, Default)]
pub struct AppConfigOverrides {
    pub opend_host: Option<String>,
    pub opend_port: Option<String>,
    pub ipc_socket_path: Option<String>,
    pub watchlist_group: Option<String>,
    pub subscription_state_path: Option<String>,
    pub connect_timeout_ms: Option<String>,
    pub request_timeout_ms: Option<String>,
    pub log_level: Option<String>,
    pub core_symbols: Option<String>,
    pub rs_benchmark: Option<String>,
}
impl AppConfigOverrides {
    fn from_env() -> Self {
        Self {
            opend_host: std::env::var("MOO_OPEND_HOST").ok(),
            opend_port: std::env::var("MOO_OPEND_PORT").ok(),
            ipc_socket_path: std::env::var("MOO_IPC_SOCKET_PATH").ok(),
            watchlist_group: std::env::var("MOO_WATCHLIST_GROUP").ok(),
            subscription_state_path: std::env::var("MOO_SUBSCRIPTION_STATE_PATH").ok(),
            connect_timeout_ms: std::env::var("MOO_CONNECT_TIMEOUT_MS").ok(),
            request_timeout_ms: std::env::var("MOO_REQUEST_TIMEOUT_MS").ok(),
            log_level: std::env::var("MOO_LOG_LEVEL")
                .or_else(|_| std::env::var("RUST_LOG"))
                .ok(),
            core_symbols: std::env::var("MOO_CORE_SYMBOLS").ok(),
            rs_benchmark: std::env::var("MOO_RS_BENCHMARK").ok(),
        }
    }
}
pub fn load_app_config() -> Result<AppConfig, MooError> {
    let path = resolve_config_path()?;
    load_app_config_from(
        path.as_deref(),
        path.is_some(),
        AppConfigOverrides::from_env(),
    )
}
pub fn load_app_config_from(
    path: Option<&std::path::Path>,
    required: bool,
    overrides: AppConfigOverrides,
) -> Result<AppConfig, MooError> {
    let mut config = AppConfig::default();
    if let Some(path) = path {
        if path.exists() {
            let content = std::fs::read_to_string(path).map_err(|e| {
                MooError::InvalidConfig(format!(
                    "failed to read config file {}: {e}",
                    path.display()
                ))
            })?;
            config = toml::from_str(&content).map_err(|e| {
                MooError::InvalidConfig(format!(
                    "failed to parse config file {}: {}",
                    path.display(),
                    sanitize_config_parse_error(&e)
                ))
            })?;
        } else if required {
            return Err(MooError::InvalidConfig(format!(
                "config file {} does not exist",
                path.display()
            )));
        }
    }
    apply_overrides(&mut config, overrides)?;
    config.validate()?;
    Ok(config)
}
fn sanitize_config_parse_error(error: &toml::de::Error) -> String {
    let message = error.message();
    if message.contains("unknown field") {
        message.to_string()
    } else {
        "invalid TOML configuration".to_string()
    }
}

fn apply_overrides(config: &mut AppConfig, values: AppConfigOverrides) -> Result<(), MooError> {
    if let Some(value) = values.opend_host {
        config.daemon.opend_host = value;
    }
    if let Some(value) = values.opend_port {
        config.daemon.opend_port = value
            .parse()
            .map_err(|_| MooError::InvalidConfig("MOO_OPEND_PORT must be u16".into()))?;
    }
    if let Some(value) = values.ipc_socket_path {
        config.daemon.ipc_socket_path = value.into();
    }
    if let Some(value) = values.watchlist_group {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(MooError::InvalidConfig(
                "MOO_WATCHLIST_GROUP is empty".into(),
            ));
        }
        config.daemon.watchlist_group = Some(trimmed.to_string());
    }
    if let Some(value) = values.subscription_state_path {
        config.daemon.subscription_state_path = value.into();
    }
    if let Some(value) = values.connect_timeout_ms {
        config.daemon.connect_timeout_ms = value
            .parse()
            .map_err(|_| MooError::InvalidConfig("MOO_CONNECT_TIMEOUT_MS must be u64".into()))?;
    }
    if let Some(value) = values.request_timeout_ms {
        config.daemon.request_timeout_ms = value
            .parse()
            .map_err(|_| MooError::InvalidConfig("MOO_REQUEST_TIMEOUT_MS must be u64".into()))?;
    }
    if let Some(value) = values.log_level {
        config.daemon.log_level = value;
    }
    if let Some(value) = values.core_symbols {
        config.market_data.core_symbols = value
            .split(',')
            .map(str::trim)
            .filter(|symbol| !symbol.is_empty())
            .map(ToOwned::to_owned)
            .collect();
    }
    if let Some(value) = values.rs_benchmark {
        config.indicators.relative_strength.benchmark = value;
    }
    Ok(())
}
impl AppConfig {
    pub fn validate(&self) -> Result<(), MooError> {
        if self
            .market_data
            .core_symbols
            .iter()
            .any(|entry| entry.trim().is_empty())
        {
            return Err(MooError::InvalidConfig(
                "core_symbols contains empty entry".into(),
            ));
        }
        parse_core_symbols(self.market_data.core_symbols.iter().map(String::as_str))?;
        parse_market_qualified_security(
            &self.indicators.relative_strength.benchmark,
            "relative-strength benchmark",
        )?;
        if let Some(overrides) = &self.indicators.relative_strength.benchmark_overrides {
            for (subject, benchmark) in overrides {
                parse_market_qualified_security(subject, "relative-strength benchmark subject")?;
                parse_market_qualified_security(benchmark, "relative-strength benchmark override")?;
            }
        }
        if self.daemon.opend_port == 0 {
            return Err(MooError::InvalidConfig(
                "opend_port must be non-zero".into(),
            ));
        }
        if self.daemon.opend_host.trim().is_empty() {
            return Err(MooError::InvalidConfig("opend_host is empty".into()));
        }
        if self.daemon.ipc_socket_path.as_os_str().is_empty() {
            return Err(MooError::InvalidConfig("ipc_socket_path is empty".into()));
        }
        super::watchlist_config::validate_watchlist(&self.daemon)?;
        if self.daemon.subscription_state_path.as_os_str().is_empty() {
            return Err(MooError::InvalidConfig(
                "subscription_state_path is empty".into(),
            ));
        }
        if !matches!(
            self.daemon.log_level.trim().to_ascii_lowercase().as_str(),
            "trace" | "debug" | "info" | "warn" | "error"
        ) {
            return Err(MooError::InvalidConfig(format!(
                "invalid log_level {:?}: expected trace, debug, info, warn, or error",
                self.daemon.log_level
            )));
        }
        if self.daemon.connect_timeout_ms == 0 || self.daemon.request_timeout_ms == 0 {
            return Err(MooError::InvalidConfig("timeouts must be non-zero".into()));
        }
        Ok(())
    }
    pub fn core_symbols_securities(&self) -> Vec<Security> {
        parse_core_symbols(self.market_data.core_symbols.iter().map(String::as_str))
            .expect("validated AppConfig contains valid core symbols")
    }
    pub fn rs_benchmark_security(&self) -> Security {
        parse_market_qualified_security(
            &self.indicators.relative_strength.benchmark,
            "relative-strength benchmark",
        )
        .expect("validated AppConfig contains valid RS benchmark")
    }

    pub fn rs_benchmark_overrides(&self) -> BTreeMap<Security, Security> {
        self.indicators
            .relative_strength
            .benchmark_overrides
            .as_ref()
            .map(|overrides| {
                overrides
                    .iter()
                    .map(|(subject, benchmark)| {
                        (
                            parse_market_qualified_security(
                                subject,
                                "relative-strength benchmark subject",
                            )
                            .expect("validated AppConfig contains valid RS benchmark subject"),
                            parse_market_qualified_security(
                                benchmark,
                                "relative-strength benchmark override",
                            )
                            .expect("validated AppConfig contains valid RS benchmark override"),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}
fn parse_market_qualified_security(entry: &str, field: &str) -> Result<Security, MooError> {
    let entry = entry.trim();
    let Some((market, code)) = entry.split_once('.') else {
        return Err(MooError::InvalidConfig(format!(
            "invalid {field} {entry:?}: expected market-qualified symbol"
        )));
    };
    let market = match market {
        "US" => Market::Us,
        "HK" => Market::Hk,
        "CN" => Market::Cn,
        _ => {
            return Err(MooError::InvalidConfig(format!(
                "invalid {field} market in {entry:?}"
            )))
        }
    };
    if code.is_empty()
        || !code
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        return Err(MooError::InvalidConfig(format!(
            "invalid {field} code in {entry:?}"
        )));
    }
    Ok(Security::new(market, code))
}
pub fn parse_core_symbols<'a>(
    entries: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<Security>, MooError> {
    let mut symbols = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let security = parse_market_qualified_security(entry, "core_symbols entry")?;
        if seen.insert(security.clone()) {
            symbols.push(security);
        }
    }
    Ok(symbols)
}
