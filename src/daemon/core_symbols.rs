use crate::{Market, MooError, Security};

use super::DaemonRuntimeConfig;

pub const DEFAULT_CORE_SYMBOLS: &str = "US.SPY,US.QQQ,US.IWM,US.IWB";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoreSymbolsConfig {
    pub symbols: Vec<Security>,
}

impl Default for CoreSymbolsConfig {
    fn default() -> Self {
        Self {
            symbols: parse_core_symbols(DEFAULT_CORE_SYMBOLS).expect("valid core symbol defaults"),
        }
    }
}

pub fn parse_core_symbols(value: &str) -> Result<Vec<Security>, MooError> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let mut symbols = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in value.split(',') {
        let entry = raw.trim();
        if entry.is_empty() {
            return Err(MooError::InvalidConfig(format!(
                "{} contains an empty entry",
                DaemonRuntimeConfig::CORE_SYMBOLS_ENV
            )));
        }
        let Some((market, code)) = entry.split_once('.') else {
            return Err(MooError::InvalidConfig(format!(
                "invalid core_symbols entry {entry:?}: expected market-qualified symbol"
            )));
        };
        let market = match market {
            "US" => Market::Us,
            "HK" => Market::Hk,
            "CN" => Market::Cn,
            _ => {
                return Err(MooError::InvalidConfig(format!(
                    "invalid core_symbols market in entry {entry:?}"
                )))
            }
        };
        if code.is_empty()
            || !code
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        {
            return Err(MooError::InvalidConfig(format!(
                "invalid core_symbols code in entry {entry:?}"
            )));
        }
        let security = Security::new(market, code);
        if seen.insert(security.clone()) {
            symbols.push(security);
        }
    }
    Ok(symbols)
}
