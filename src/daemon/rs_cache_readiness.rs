use std::collections::VecDeque;

use crate::{daemon::kline_cache::KlineCandle, MarketStateKind, Security};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EasternSessionContext {
    pub date: String,
    pub time: String,
    pub potentially_active: bool,
}

pub fn eastern_session_context(now_secs: u64) -> EasternSessionContext {
    let et = crate::daemon::runtime_policy::utc_to_et_timestamp(now_secs);
    let date = crate::daemon::runtime_policy::unix_to_ymd(et);
    let days = et / 86_400;
    let weekday = (days + 4) % 7;
    let seconds = et % 86_400;
    let potentially_active =
        (1..=5).contains(&weekday) && (9 * 3_600 + 30 * 60..16 * 3_600).contains(&seconds);
    EasternSessionContext {
        date,
        time: format!(
            "{:02}:{:02}:{:02}",
            seconds / 3_600,
            seconds % 3_600 / 60,
            seconds % 60
        ),
        potentially_active,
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
        Some(MarketStateKind::Halted) if context.potentially_active => {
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
            if context.potentially_active =>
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
    time_key.ends_with(" 09:30:00") || time_key.ends_with(" 09:31:00")
}

fn is_session_end(time_key: &str) -> bool {
    time_key.ends_with(" 13:00:00") || time_key.ends_with(" 16:00:00")
}
