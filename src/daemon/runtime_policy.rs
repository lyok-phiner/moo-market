//! Daemon runtime policy: market session detection and configuration boundary.
//!
//! This module defines the daemon's runtime policy for market session state.
//! The policy is testable with injected time values and does not require OpenD.

use std::sync::Arc;
use std::time::SystemTime;

// ---------------------------------------------------------------------------
// Market Session State
// ---------------------------------------------------------------------------

/// Market session state: determined by policy per market/symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketSessionState {
    /// Market is confirmed open for trading.
    Open,
    /// Market is confirmed closed.
    Closed,
    /// Market session cannot be determined (unsupported market, unknown holiday).
    Unknown,
}

/// Structured decision output from market session policy.
#[derive(Debug, Clone)]
pub struct MarketSessionDecision {
    pub state: MarketSessionState,
    pub reason: String,
}

impl MarketSessionDecision {
    pub fn open(reason: impl Into<String>) -> Self {
        Self {
            state: MarketSessionState::Open,
            reason: reason.into(),
        }
    }
    pub fn closed(reason: impl Into<String>) -> Self {
        Self {
            state: MarketSessionState::Closed,
            reason: reason.into(),
        }
    }
    pub fn unknown(reason: impl Into<String>) -> Self {
        Self {
            state: MarketSessionState::Unknown,
            reason: reason.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Market Holiday Provider
// ---------------------------------------------------------------------------

/// Trait for determining if a date is a market holiday.
pub trait MarketHolidayProvider: Send + Sync {
    fn is_holiday(&self, market: &str, date_ymd: &str) -> bool;
}

/// Default holiday provider — assumes no holidays.
/// Without a real calendar, we never declare a holiday.
#[derive(Debug, Clone)]
pub struct NoHolidayProvider;

impl MarketHolidayProvider for NoHolidayProvider {
    fn is_holiday(&self, _market: &str, _date_ymd: &str) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// US Market Session Logic
// ---------------------------------------------------------------------------

/// US market session logic (NYSE/Nasdaq).
pub struct UsMarketSession {
    pub holiday_provider: Box<dyn MarketHolidayProvider>,
}

impl UsMarketSession {
    pub fn new(holiday_provider: Box<dyn MarketHolidayProvider>) -> Self {
        Self { holiday_provider }
    }

    pub fn state_at(&self, now_secs: u64) -> MarketSessionDecision {
        let et_secs = utc_to_et_timestamp(now_secs);
        let et_days = et_secs / 86400;
        let dow = ((et_days + 4) % 7) as u32;
        if dow == 0 || dow == 6 {
            return MarketSessionDecision::closed("US market: weekend");
        }
        let tod = et_secs % 86400;
        let open_secs = 9 * 3600 + 30 * 60;
        let close_secs = 16 * 3600;
        if tod < open_secs {
            return MarketSessionDecision::closed("US market: before open");
        }
        if tod >= close_secs {
            return MarketSessionDecision::closed("US market: after close");
        }
        if self
            .holiday_provider
            .is_holiday("US", &unix_to_ymd(now_secs))
        {
            return MarketSessionDecision::closed("US market: holiday");
        }
        MarketSessionDecision::open("US market: regular trading hours")
    }
}

// ---------------------------------------------------------------------------
// Market Session Policy (dispatcher)
// ---------------------------------------------------------------------------

pub struct MarketSessionPolicy {
    pub us_policy: UsMarketSession,
}

impl Default for MarketSessionPolicy {
    fn default() -> Self {
        Self {
            us_policy: UsMarketSession::new(Box::new(NoHolidayProvider)),
        }
    }
}

impl MarketSessionPolicy {
    pub fn new(us_policy: UsMarketSession) -> Self {
        Self { us_policy }
    }

    /// Determine session state for a given market code.
    pub fn session_for_market(&self, market_code: &str, now_secs: u64) -> MarketSessionDecision {
        match market_code {
            "Us" | "US" => self.us_policy.state_at(now_secs),
            "Hk" | "HK" | "Cn" | "CN" => MarketSessionDecision::unknown(format!(
                "Market '{market_code}' session not implemented"
            )),
            other => MarketSessionDecision::unknown(format!("Unknown market code '{other}'")),
        }
    }

    /// Determine session from a `Security`'s market.
    pub fn session_for_security(
        &self,
        security: &crate::Security,
        now_secs: u64,
    ) -> MarketSessionDecision {
        let code = match security.market {
            crate::Market::Us => "US",
            crate::Market::Hk => "HK",
            crate::Market::Cn => "CN",
            crate::Market::Unknown(ref s) => s.as_str(),
        };
        self.session_for_market(code, now_secs)
    }

    pub fn is_open_at(&self, now_secs: u64) -> bool {
        self.us_policy.state_at(now_secs).state == MarketSessionState::Open
    }

    pub fn current_decision(&self) -> MarketSessionDecision {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        self.us_policy.state_at(now.as_secs())
    }
}

// ---------------------------------------------------------------------------
// Market Session Provider Abstraction
// ---------------------------------------------------------------------------

/// Source of a market session decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketSessionDecisionSource {
    OpenD,
    PolicyFallback,
    Unknown,
}

/// Extended decision with source tracking.
#[derive(Debug, Clone)]
pub struct MarketSessionDecisionWithSource {
    pub decision: MarketSessionDecision,
    pub source: MarketSessionDecisionSource,
    /// Raw OpenD market-state value, preserved for diagnostics.
    pub raw_state: Option<i32>,
}

impl MarketSessionDecisionWithSource {
    pub fn new(decision: MarketSessionDecision, source: MarketSessionDecisionSource) -> Self {
        Self {
            decision,
            source,
            raw_state: None,
        }
    }
}

/// OpenD-backed market session provider that coordinates OpenD market-state
/// queries and policy fallback.
pub struct OpenDMarketSessionProvider {
    client: Arc<dyn crate::daemon::DaemonQuoteClient>,
    policy: MarketSessionPolicy,
}

impl OpenDMarketSessionProvider {
    pub fn new(
        client: Arc<dyn crate::daemon::DaemonQuoteClient>,
        policy: MarketSessionPolicy,
    ) -> Self {
        Self { client, policy }
    }

    /// Decide session state for all symbols. OpenD is authoritative; fallback
    /// on error.
    pub async fn decide_for_symbols(
        &self,
        symbols: &[crate::Security],
    ) -> Vec<MarketSessionDecisionWithSource> {
        if symbols.is_empty() {
            return Vec::new();
        }
        match self.client.get_market_state(symbols.to_vec()).await {
            Ok(states) => self.decisions_from_opend(states, symbols),
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "OpenD get_market_state failed; using policy fallback"
                );
                self.fallback_decisions(symbols)
            }
        }
    }

    fn decisions_from_opend(
        &self,
        states: Vec<crate::MarketState>,
        symbols: &[crate::Security],
    ) -> Vec<MarketSessionDecisionWithSource> {
        use crate::MarketStateKind;
        // Key by full Security identity (market + code + security_type)
        let mut sec_to_state: std::collections::HashMap<crate::Security, &crate::MarketState> =
            std::collections::HashMap::new();
        for ms in &states {
            sec_to_state.insert(ms.security.clone(), ms);
        }
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        symbols
            .iter()
            .map(|sym| {
                if let Some(ms) = sec_to_state.get(sym) {
                    let decision = match ms.state {
                        MarketStateKind::Regular
                        | MarketStateKind::PreMarket
                        | MarketStateKind::Auction => MarketSessionDecision::open(format!(
                            "OpenD market state: {:?}",
                            ms.state
                        )),
                        MarketStateKind::Closed
                        | MarketStateKind::AfterHours
                        | MarketStateKind::Halted => MarketSessionDecision::closed(format!(
                            "OpenD market state: {:?}",
                            ms.state
                        )),
                        MarketStateKind::Unknown(r) => MarketSessionDecision::unknown(format!(
                            "OpenD market state: unknown raw={}",
                            r
                        )),
                        MarketStateKind::Unavailable => MarketSessionDecision::unknown(
                            "OpenD market state: unavailable".to_string(),
                        ),
                    };
                    MarketSessionDecisionWithSource {
                        decision,
                        source: MarketSessionDecisionSource::OpenD,
                        raw_state: ms.raw_state,
                    }
                } else {
                    // Symbol not in OpenD response; use policy fallback
                    let decision = self.policy.session_for_security(sym, now.as_secs());
                    MarketSessionDecisionWithSource {
                        decision,
                        source: MarketSessionDecisionSource::PolicyFallback,
                        raw_state: None,
                    }
                }
            })
            .collect()
    }

    fn fallback_decisions(
        &self,
        symbols: &[crate::Security],
    ) -> Vec<MarketSessionDecisionWithSource> {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        symbols
            .iter()
            .map(|sym| {
                let decision = self.policy.session_for_security(sym, now.as_secs());
                MarketSessionDecisionWithSource {
                    decision,
                    source: MarketSessionDecisionSource::PolicyFallback,
                    raw_state: None,
                }
            })
            .collect()
    }
}

pub use super::runtime_policy_time::{
    current_us_trading_date_string, default_lookback_days_for_period, history_kline_date_range,
    today_date_string, unix_epoch_days_to_date,
};
pub(crate) use super::runtime_policy_time::{unix_to_ymd, utc_to_et_timestamp};

#[cfg(test)]
#[path = "runtime_policy_tests.rs"]
mod runtime_policy_tests;
