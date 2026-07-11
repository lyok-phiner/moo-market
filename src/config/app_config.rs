use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Market, MooError, Security};

/// Root configuration model for the moo project.
/// Loaded from TOML config file (optional) with environment variable overrides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(default)]
    pub daemon: DaemonConfig,
    #[serde(default)]
    pub market_data: MarketDataConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaemonConfig {
    /// OpenD host (env: MOO_OPEND_HOST)
    #[serde(default = "default_opend_host")]
    pub opend_host: String,
    /// OpenD port (env: MOO_OPEND_PORT)
    #[serde(default = "default_opend_port")]
    pub opend_port: u16,
    /// IPC socket path (env: MOO_IPC_SOCKET_PATH)
    #[serde(default = "default_ipc_socket_path")]
    pub ipc_socket_path: PathBuf,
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
            subscription_state_path: default_subscription_state_path(),
            connect_timeout_ms: default_connect_timeout_ms(),
            request_timeout_ms: default_request_timeout_ms(),
            log_level: default_log_level(),
        }
    }
}

fn default_core_symbols() -> Vec<String> {
    crate::daemon::DEFAULT_CORE_SYMBOLS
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

/// Load AppConfig from file, merging environment overrides.
pub fn load_app_config() -> Result<AppConfig, MooError> {
    let mut config = AppConfig::default();

    if let Some(path) = resolve_config_path()? {
        let content = std::fs::read_to_string(&path).map_err(|e| {
            MooError::InvalidConfig(format!(
                "failed to read config file {}: {e}",
                path.display()
            ))
        })?;
        config = toml::from_str(&content).map_err(|e| {
            MooError::InvalidConfig(format!(
                "failed to parse config file {}: {e}",
                path.display()
            ))
        })?;
    }

    // Environment overrides
    if let Ok(val) = std::env::var("MOO_OPEND_HOST") {
        config.daemon.opend_host = val;
    }
    if let Ok(val) = std::env::var("MOO_OPEND_PORT") {
        config.daemon.opend_port = val
            .parse::<u16>()
            .map_err(|_| MooError::InvalidConfig("MOO_OPEND_PORT must be u16".into()))?;
    }
    if let Ok(val) = std::env::var("MOO_IPC_SOCKET_PATH") {
        config.daemon.ipc_socket_path = PathBuf::from(val);
    }
    if let Ok(val) = std::env::var("MOO_SUBSCRIPTION_STATE_PATH") {
        config.daemon.subscription_state_path = PathBuf::from(val);
    }
    if let Ok(val) = std::env::var("MOO_CONNECT_TIMEOUT_MS") {
        config.daemon.connect_timeout_ms = val
            .parse::<u64>()
            .map_err(|_| MooError::InvalidConfig("MOO_CONNECT_TIMEOUT_MS must be u64".into()))?;
    }
    if let Ok(val) = std::env::var("MOO_REQUEST_TIMEOUT_MS") {
        config.daemon.request_timeout_ms = val
            .parse::<u64>()
            .map_err(|_| MooError::InvalidConfig("MOO_REQUEST_TIMEOUT_MS must be u64".into()))?;
    }
    if let Ok(val) = std::env::var("MOO_LOG_LEVEL").or_else(|_| std::env::var("RUST_LOG")) {
        config.daemon.log_level = val;
    }
    if let Ok(val) = std::env::var("MOO_CORE_SYMBOLS") {
        if val.trim().is_empty() {
            config.market_data.core_symbols = Vec::new();
        } else {
            config.market_data.core_symbols = val
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }

    config.validate()?;
    Ok(config)
}

impl AppConfig {
    pub fn validate(&self) -> Result<(), MooError> {
        for entry in &self.market_data.core_symbols {
            if entry.trim().is_empty() {
                return Err(MooError::InvalidConfig(
                    "core_symbols contains empty entry".into(),
                ));
            }
            let Some((market, code)) = entry.split_once('.') else {
                return Err(MooError::InvalidConfig(format!(
                    "invalid core_symbols entry {entry:?}: expected market-qualified symbol"
                )));
            };
            match market {
                "US" | "HK" | "CN" => {}
                _ => {
                    return Err(MooError::InvalidConfig(format!(
                        "invalid core_symbols market {market:?} in entry {entry:?}"
                    )))
                }
            }
            if code.is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "invalid core_symbols entry {entry:?}: empty code"
                )));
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
        if self.daemon.connect_timeout_ms == 0 || self.daemon.request_timeout_ms == 0 {
            return Err(MooError::InvalidConfig("timeouts must be non-zero".into()));
        }
        Ok(())
    }

    pub fn core_symbols_securities(&self) -> Vec<Security> {
        let mut seen = std::collections::HashSet::new();
        let mut result = Vec::new();
        for entry in &self.market_data.core_symbols {
            if let Some((market, code)) = entry.split_once('.') {
                let m = match market {
                    "US" => Market::Us,
                    "HK" => Market::Hk,
                    "CN" => Market::Cn,
                    _ => continue,
                };
                let security = Security::new(m, code);
                if seen.insert(security.clone()) {
                    result.push(security);
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_used_when_no_file_exists() {
        let config = AppConfig::default();
        assert_eq!(config.daemon.opend_host, "127.0.0.1");
        assert_eq!(config.daemon.opend_port, 11111);
    }

    #[test]
    fn core_symbols_defaults_to_four_etfs() {
        let config = AppConfig::default();
        assert_eq!(config.market_data.core_symbols.len(), 4);
        assert!(config
            .market_data
            .core_symbols
            .contains(&"US.SPY".to_string()));
    }

    #[test]
    fn core_symbols_empty_array_disables() {
        let config = AppConfig {
            market_data: MarketDataConfig {
                core_symbols: Vec::new(),
            },
            ..Default::default()
        };
        assert!(config.core_symbols_securities().is_empty());
    }

    #[test]
    fn core_symbols_deduplicate() {
        let config = AppConfig {
            market_data: MarketDataConfig {
                core_symbols: vec!["US.SPY".into(), "US.SPY".into()],
            },
            ..Default::default()
        };
        assert_eq!(config.core_symbols_securities().len(), 1);
    }
}
