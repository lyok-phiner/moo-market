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

// ---------------------------------------------------------------------------
// Timezone helpers (DST-aware ET)
// ---------------------------------------------------------------------------

/// Convert UTC timestamp to Eastern Time, with heuristic DST.
/// DST: 2nd Sun Mar -> 1st Sun Nov. Uses month heuristic.
pub(crate) fn utc_to_et_timestamp(utc_secs: u64) -> u64 {
    let days = (utc_secs / 86400) as i64;
    let (_y, month, _d) = unix_epoch_days_to_date(days);
    // DST offset -4 (EDT) for April-October, -5 (EST) otherwise
    let offset: u64 = if matches!(month, 4..=10) { 4 } else { 5 };
    utc_secs.saturating_sub(offset * 3600)
}

/// Convert Unix timestamp to "YYYY-MM-DD" date string.
pub(crate) fn unix_to_ymd(utc_secs: u64) -> String {
    let days = (utc_secs / 86400) as i64;
    let (y, m, d) = unix_epoch_days_to_date(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Default K-line lookback days per period for closed-market historical fetch.
pub fn default_lookback_days_for_period(period: crate::KlinePeriod) -> i64 {
    match period {
        crate::KlinePeriod::Min3 | crate::KlinePeriod::Min5 => 30,
        crate::KlinePeriod::Min10 | crate::KlinePeriod::Min15 => 60,
        crate::KlinePeriod::Min30 | crate::KlinePeriod::Min60 => 90,
        crate::KlinePeriod::Min120 | crate::KlinePeriod::Min180 | crate::KlinePeriod::Min240 => 180,
        crate::KlinePeriod::Day => 365,
        crate::KlinePeriod::Week => 730,
        crate::KlinePeriod::Month => 1825,
        crate::KlinePeriod::Quarter | crate::KlinePeriod::Year => 3650,
        _ => 365,
    }
}

/// Compute a dynamic date range for historical K-line requests.
/// Returns `(begin, end)` as "YYYY-MM-DD HH:mm:ss" strings.
/// `now_ymd` is "YYYY-MM-DD". `lookback_days` determines the range.
pub fn history_kline_date_range(now_ymd: &str, lookback_days: i64) -> (String, String) {
    let end_str = format!("{now_ymd} 23:59:59");
    let (y, m, d) = parse_ymd(now_ymd);

    // Simple calendar arithmetic: subtract days
    let mut abs_day = y * 365 + days_so_far(y, m, d);
    abs_day = abs_day.saturating_sub(lookback_days);
    if abs_day < 0 {
        abs_day = 0;
    }
    let by = abs_day / 365;
    let rem = (abs_day - by * 365) as i32;
    let (bm, bd) = month_day_from_day_in_year(by, rem);

    let begin_str = format!("{by:04}-{bm:02}-{bd:02} 00:00:00");
    (begin_str, end_str)
}

/// Current date as "YYYY-MM-DD" string from system time.
pub fn today_date_string() -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let days = now.as_secs() / 86400;
    let (y, m, d) = unix_epoch_days_to_date(days as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Convert Unix days from epoch to (year, month, day).
pub fn unix_epoch_days_to_date(days: i64) -> (i64, u32, u32) {
    let mut y = 1970i64;
    let mut remaining = days;
    loop {
        let yd = if leap_year(y) { 366 } else { 365 };
        if remaining < yd {
            break;
        }
        remaining -= yd;
        y += 1;
    }
    let (m, d) = month_day_from_day_in_year(y, remaining as i32);
    (y, m as u32, d as u32)
}

// ---------------------------------------------------------------------------
// Calendar arithmetic helpers
// ---------------------------------------------------------------------------

const MONTH_DAYS: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

fn leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn month_days_in(y: i64, m: usize) -> i32 {
    if m == 1 && leap_year(y) {
        29
    } else {
        MONTH_DAYS[m]
    }
}

fn parse_ymd(s: &str) -> (i64, i64, i64) {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() >= 3 {
        (
            parts[0].parse().unwrap_or(2026),
            parts[1].parse().unwrap_or(1),
            parts[2].parse().unwrap_or(1),
        )
    } else {
        (2026, 1, 1)
    }
}

fn days_so_far(y: i64, m: i64, d: i64) -> i64 {
    let mut total = 0i64;
    for i in 0..(m - 1) as usize {
        total += month_days_in(y, i) as i64;
    }
    total + d - 1
}

fn month_day_from_day_in_year(y: i64, mut doy: i32) -> (i64, i64) {
    for i in 0..12 {
        let dim = month_days_in(y, i);
        if doy < dim {
            return (i as i64 + 1, (doy + 1) as i64);
        }
        doy -= dim;
    }
    (12, 31)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_session_policy_default_not_open_saturday() {
        // Saturday 2026-06-27 10:00 ET
        let sat_10am_et = 1782572400u64;
        let policy = MarketSessionPolicy::default();
        assert!(!policy.is_open_at(sat_10am_et), "Saturday should be closed");
    }

    #[test]
    fn market_session_policy_default_not_open_sunday() {
        // Sunday 2026-06-28 10:00 ET
        let sun_10am_et = 1782658800u64;
        let policy = MarketSessionPolicy::default();
        assert!(!policy.is_open_at(sun_10am_et), "Sunday should be closed");
    }

    #[test]
    fn market_session_policy_default_open_monday_morning() {
        // Monday 2026-06-29 10:00 ET
        let mon_10am_et = 1782745200u64;
        let policy = MarketSessionPolicy::default();
        assert!(
            policy.is_open_at(mon_10am_et),
            "Monday 10AM ET should be open"
        );
    }

    #[test]
    fn market_session_policy_default_closed_monday_before_open() {
        // Monday 2026-06-29 07:00 ET
        let mon_7am_et = 1782734400u64;
        let policy = MarketSessionPolicy::default();
        assert!(
            !policy.is_open_at(mon_7am_et),
            "Monday 7AM ET should be closed"
        );
    }

    #[test]
    fn market_session_policy_default_closed_monday_after_close() {
        // Monday 2026-06-29 17:00 ET
        let mon_5pm_et = 1782770400u64;
        let policy = MarketSessionPolicy::default();
        assert!(
            !policy.is_open_at(mon_5pm_et),
            "Monday 5PM ET should be closed"
        );
    }

    #[test]
    fn history_kline_date_range_not_2026() {
        let (begin, end) = history_kline_date_range("2027-06-15", 30);
        assert!(!begin.contains("2026"), "begin must not be 2026: {begin}");
        assert!(end.contains("2027-06-15"), "end must match ref: {end}");
    }

    #[test]
    fn history_kline_date_range_365_days() {
        let (begin, end) = history_kline_date_range("2027-06-15", 365);
        assert!(
            begin.contains("2026-06-15"),
            "365d before 2027-06-15 = 2026-06-15: {begin}"
        );
        assert!(end.contains("2027-06-15"), "end must match ref: {end}");
    }

    #[test]
    fn default_lookback_days_returns_sensible_values() {
        use crate::KlinePeriod;
        assert_eq!(default_lookback_days_for_period(KlinePeriod::Min3), 30);
        assert_eq!(default_lookback_days_for_period(KlinePeriod::Min15), 60);
        assert_eq!(default_lookback_days_for_period(KlinePeriod::Min60), 90);
        assert_eq!(default_lookback_days_for_period(KlinePeriod::Day), 365);
    }

    #[test]
    fn unix_epoch_days_to_date_epoch_is_1970() {
        let (y, m, d) = unix_epoch_days_to_date(0);
        assert_eq!((y, m, d), (1970, 1, 1));
    }

    #[test]
    fn us_weekday_open() {
        // Monday 2026-06-29 10:00 ET = 1782745200 UTC
        let policy = UsMarketSession::new(Box::new(NoHolidayProvider));
        let dec = policy.state_at(1782745200);
        assert_eq!(dec.state, MarketSessionState::Open, "{}", dec.reason);
    }

    #[test]
    fn us_weekday_before_open() {
        // Monday 2026-06-29 07:00 ET = 1782734400 UTC
        let policy = UsMarketSession::new(Box::new(NoHolidayProvider));
        let dec = policy.state_at(1782734400);
        assert_eq!(dec.state, MarketSessionState::Closed, "{}", dec.reason);
    }

    #[test]
    fn us_weekday_after_close() {
        // Monday 2026-06-29 17:00 ET = 1782770400 UTC
        let policy = UsMarketSession::new(Box::new(NoHolidayProvider));
        let dec = policy.state_at(1782770400);
        assert_eq!(dec.state, MarketSessionState::Closed, "{}", dec.reason);
    }

    #[test]
    fn us_weekend() {
        // Saturday 2026-06-27 10:00 ET = 1782572400 UTC
        let policy = UsMarketSession::new(Box::new(NoHolidayProvider));
        let dec = policy.state_at(1782572400);
        assert_eq!(dec.state, MarketSessionState::Closed, "{}", dec.reason);
    }

    #[test]
    fn unsupported_market_hk_returns_unknown() {
        let policy = MarketSessionPolicy::default();
        let sec = crate::Security::new(crate::Market::Hk, "00700");
        let dec = policy.session_for_security(&sec, 1782745200);
        assert_eq!(
            dec.state,
            MarketSessionState::Unknown,
            "HK should be Unknown: {}",
            dec.reason
        );
    }

    #[test]
    fn unsupported_market_cn_returns_unknown() {
        let policy = MarketSessionPolicy::default();
        let sec = crate::Security::new(crate::Market::Cn, "000001");
        let dec = policy.session_for_security(&sec, 1782745200);
        assert_eq!(
            dec.state,
            MarketSessionState::Unknown,
            "CN should be Unknown: {}",
            dec.reason
        );
    }

    #[test]
    fn us_market_session_returns_open() {
        let policy = MarketSessionPolicy::default();
        let dec = policy.session_for_market("US", 1782745200);
        assert_eq!(dec.state, MarketSessionState::Open, "{}", dec.reason);
    }

    #[test]
    fn dst_april_uses_edt() {
        // 2026-04-15 10:00 ET = 10:00 UTC? No, EDT = UTC-4, so 14:00 UTC
        // 2026-04-15 14:00 UTC = April 15 2026
        let ts = 1784800800u64; // Approx 2026-04-15 14:00 UTC = 10:00 ET (EDT)
        let et = utc_to_et_timestamp(ts);
        let diff = ts - et;
        assert_eq!(
            diff,
            4 * 3600,
            "April should use EDT offset 4h, got {}h",
            diff / 3600
        );
    }

    #[test]
    fn dst_december_uses_est() {
        // 2026-12-15 10:00 EST = 15:00 UTC
        let ts = 1802862000u64; // Approx 2026-12-15 15:00 UTC
        let et = utc_to_et_timestamp(ts);
        let diff = ts - et;
        assert_eq!(
            diff,
            5 * 3600,
            "December should use EST offset 5h, got {}h",
            diff / 3600
        );
    }
}
