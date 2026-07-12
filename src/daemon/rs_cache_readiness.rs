use std::collections::VecDeque;

use crate::{daemon::kline_cache::KlineCandle, MarketStateKind, Security};

const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 3_600;
const SECONDS_PER_DAY: u64 = 86_400;
const OPENING_AUCTION_START_SECONDS: u64 = 9 * SECONDS_PER_HOUR + 25 * SECONDS_PER_MINUTE;
const REGULAR_OPEN_SECONDS: u64 = 9 * SECONDS_PER_HOUR + 30 * SECONDS_PER_MINUTE;
const REGULAR_CLOSE_SECONDS: u64 = 16 * SECONDS_PER_HOUR;
const CLOSING_GRACE_END_SECONDS: u64 = REGULAR_CLOSE_SECONDS + 5 * SECONDS_PER_MINUTE;
const OFFICIAL_OPEN_TIME: &str = " 09:30:00";
const OPEND_END_LABELED_OPEN_TIME: &str = " 09:31:00";
const HALF_DAY_COMPLETION_TIME: &str = " 13:00:00";
const FULL_DAY_COMPLETION_TIME: &str = " 16:00:00";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EasternSessionWindows {
    pub opening_auction_start_seconds: u64,
    pub regular_open_seconds: u64,
    pub regular_close_seconds: u64,
    pub closing_grace_end_seconds: u64,
}

pub const EASTERN_SESSION_WINDOWS: EasternSessionWindows = EasternSessionWindows {
    opening_auction_start_seconds: OPENING_AUCTION_START_SECONDS,
    regular_open_seconds: REGULAR_OPEN_SECONDS,
    regular_close_seconds: REGULAR_CLOSE_SECONDS,
    closing_grace_end_seconds: CLOSING_GRACE_END_SECONDS,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RsCacheSession {
    Active { trading_date: String },
    HaltedDuringActiveSession { trading_date: String },
    Inactive,
    UnknownPotentiallyActive { eastern_date: String },
    UnknownSafelyInactive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum K1mCacheReadiness {
    Ready { trading_date: String },
    Empty,
    Incomplete,
    MissingOpen,
    StaleForActiveSession,
    DateMisaligned,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EasternSessionBoundary {
    SafelyInactive,
    PotentialOpeningAuction,
    RegularSession,
    PotentialClosingAuction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EasternSessionContext {
    pub date: String,
    pub time: String,
    pub boundary: EasternSessionBoundary,
}

impl EasternSessionContext {
    pub fn potentially_active(&self) -> bool {
        self.boundary != EasternSessionBoundary::SafelyInactive
    }
}

pub fn eastern_session_context(now_secs: u64) -> EasternSessionContext {
    let et = crate::daemon::runtime_policy::utc_to_et_timestamp(now_secs);
    let date = crate::daemon::runtime_policy::unix_to_ymd(et);
    let days = et / SECONDS_PER_DAY;
    let weekday = (days + 4) % 7;
    let seconds = et % SECONDS_PER_DAY;
    let windows = EASTERN_SESSION_WINDOWS;
    let boundary = if !(1..=5).contains(&weekday) {
        EasternSessionBoundary::SafelyInactive
    } else if (windows.opening_auction_start_seconds..windows.regular_open_seconds)
        .contains(&seconds)
    {
        EasternSessionBoundary::PotentialOpeningAuction
    } else if (windows.regular_open_seconds..windows.regular_close_seconds).contains(&seconds) {
        EasternSessionBoundary::RegularSession
    } else if (windows.regular_close_seconds..=windows.closing_grace_end_seconds).contains(&seconds)
    {
        EasternSessionBoundary::PotentialClosingAuction
    } else {
        EasternSessionBoundary::SafelyInactive
    };
    EasternSessionContext {
        date,
        time: format!(
            "{:02}:{:02}:{:02}",
            seconds / SECONDS_PER_HOUR,
            seconds % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
            seconds % SECONDS_PER_MINUTE
        ),
        boundary,
    }
}

pub fn session_from_market_state(
    state: Option<&MarketStateKind>,
    context: &EasternSessionContext,
) -> RsCacheSession {
    match state {
        Some(MarketStateKind::Regular | MarketStateKind::Auction) => RsCacheSession::Active {
            trading_date: context.date.clone(),
        },
        Some(MarketStateKind::Halted) if context.potentially_active() => {
            RsCacheSession::HaltedDuringActiveSession {
                trading_date: context.date.clone(),
            }
        }
        Some(
            MarketStateKind::PreMarket
            | MarketStateKind::AfterHours
            | MarketStateKind::Closed
            | MarketStateKind::Halted,
        ) => RsCacheSession::Inactive,
        Some(MarketStateKind::Unknown(_) | MarketStateKind::Unavailable) | None
            if context.potentially_active() =>
        {
            RsCacheSession::UnknownPotentiallyActive {
                eastern_date: context.date.clone(),
            }
        }
        Some(MarketStateKind::Unknown(_) | MarketStateKind::Unavailable) | None => {
            RsCacheSession::UnknownSafelyInactive
        }
    }
}

pub fn assess_k1m_cache(
    security: &Security,
    candles: Option<&VecDeque<KlineCandle>>,
    session: RsCacheSession,
) -> K1mCacheReadiness {
    let Some(candles) = candles else {
        return K1mCacheReadiness::Empty;
    };
    if candles.is_empty() {
        return K1mCacheReadiness::Empty;
    }
    if candles
        .iter()
        .any(|c| &c.security != security || !valid_ohlc(c))
    {
        return K1mCacheReadiness::Invalid;
    }
    if !candles.iter().map(|c| c.time_key.as_str()).is_sorted() {
        return K1mCacheReadiness::Incomplete;
    }
    let Some(latest_date) = candles
        .iter()
        .filter_map(|c| date_part(&c.time_key))
        .max()
        .map(str::to_string)
    else {
        return K1mCacheReadiness::Invalid;
    };
    let latest: Vec<_> = candles
        .iter()
        .filter(|c| date_part(&c.time_key) == Some(latest_date.as_str()))
        .collect();
    let Some(open) = latest.iter().find(|c| is_open_boundary(&c.time_key)) else {
        return K1mCacheReadiness::MissingOpen;
    };
    if !open.open.is_finite() || open.open <= 0.0 {
        return K1mCacheReadiness::MissingOpen;
    }
    match session {
        RsCacheSession::Active { trading_date }
        | RsCacheSession::HaltedDuringActiveSession { trading_date }
            if latest_date != trading_date =>
        {
            K1mCacheReadiness::StaleForActiveSession
        }
        RsCacheSession::UnknownPotentiallyActive { eastern_date }
            if latest_date != eastern_date =>
        {
            K1mCacheReadiness::StaleForActiveSession
        }
        RsCacheSession::Active { .. }
        | RsCacheSession::HaltedDuringActiveSession { .. }
        | RsCacheSession::UnknownPotentiallyActive { .. } => K1mCacheReadiness::Ready {
            trading_date: latest_date,
        },
        RsCacheSession::Inactive | RsCacheSession::UnknownSafelyInactive => {
            if latest.iter().any(|c| is_session_end(&c.time_key)) {
                K1mCacheReadiness::Ready {
                    trading_date: latest_date,
                }
            } else {
                K1mCacheReadiness::Incomplete
            }
        }
    }
}

fn valid_ohlc(candle: &KlineCandle) -> bool {
    [candle.open, candle.high, candle.low, candle.close]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
}

fn date_part(time_key: &str) -> Option<&str> {
    let (date, _) = time_key.split_once(' ')?;
    (date.len() == 10).then_some(date)
}

fn is_open_boundary(time_key: &str) -> bool {
    time_key.ends_with(OFFICIAL_OPEN_TIME) || time_key.ends_with(OPEND_END_LABELED_OPEN_TIME)
}

fn is_session_end(time_key: &str) -> bool {
    time_key.ends_with(HALF_DAY_COMPLETION_TIME) || time_key.ends_with(FULL_DAY_COMPLETION_TIME)
}
