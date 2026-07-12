use std::collections::VecDeque;

use crate::{daemon::kline_cache::KlineCandle, MarketStateKind, Security};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RsCacheSession {
    Active { trading_date: String },
    Inactive,
    Unknown,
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

pub fn session_from_market_state(state: &MarketStateKind, trading_date: &str) -> RsCacheSession {
    match state {
        MarketStateKind::Regular | MarketStateKind::Auction => RsCacheSession::Active {
            trading_date: trading_date.to_string(),
        },
        MarketStateKind::PreMarket
        | MarketStateKind::AfterHours
        | MarketStateKind::Closed
        | MarketStateKind::Halted => RsCacheSession::Inactive,
        MarketStateKind::Unknown(_) | MarketStateKind::Unavailable => RsCacheSession::Unknown,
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
    if latest.is_empty() {
        return K1mCacheReadiness::Empty;
    }
    if latest
        .iter()
        .any(|c| date_part(&c.time_key) != Some(latest_date.as_str()))
    {
        return K1mCacheReadiness::DateMisaligned;
    }
    let Some(open) = latest.iter().find(|c| is_open_boundary(&c.time_key)) else {
        return K1mCacheReadiness::MissingOpen;
    };
    if !open.open.is_finite() || open.open <= 0.0 {
        return K1mCacheReadiness::MissingOpen;
    }
    match session {
        RsCacheSession::Active { trading_date } if latest_date != trading_date => {
            K1mCacheReadiness::StaleForActiveSession
        }
        RsCacheSession::Active { .. } => K1mCacheReadiness::Ready {
            trading_date: latest_date,
        },
        RsCacheSession::Inactive | RsCacheSession::Unknown => {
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
