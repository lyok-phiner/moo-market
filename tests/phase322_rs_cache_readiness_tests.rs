use std::collections::VecDeque;

use moo::{
    daemon::{
        kline_cache::KlineCandle,
        rs_cache_readiness::{assess_k1m_cache, K1mCacheReadiness, RsCacheSession},
    },
    KlinePeriod, Market, Security,
};

fn security() -> Security {
    Security::new(Market::Us, "QQQ")
}

fn candle(date: &str, time: &str, open: f64) -> KlineCandle {
    KlineCandle {
        security: security(),
        interval: KlinePeriod::Min1,
        time_key: format!("{date} {time}"),
        open,
        high: open + 1.0,
        low: open - 1.0,
        close: open + 0.5,
        volume: Some(1),
        turnover: None,
        is_blank: false,
        update_time: None,
    }
}

fn series(items: Vec<KlineCandle>) -> VecDeque<KlineCandle> {
    items.into()
}

#[test]
fn closed_market_reconnect_reuses_latest_completed_session_cache() {
    let candles = series(vec![
        candle("2026-07-10", "09:31:00", 500.0),
        candle("2026-07-10", "16:00:00", 500.0),
    ]);
    assert!(matches!(
        assess_k1m_cache(&security(), Some(&candles), RsCacheSession::Inactive),
        K1mCacheReadiness::Ready { .. }
    ));
}

#[test]
fn active_new_session_rejects_prior_session_only_cache() {
    let candles = series(vec![
        candle("2026-07-10", "09:31:00", 500.0),
        candle("2026-07-10", "16:00:00", 500.0),
    ]);
    assert_eq!(
        assess_k1m_cache(
            &security(),
            Some(&candles),
            RsCacheSession::Active {
                trading_date: "2026-07-13".into(),
            },
        ),
        K1mCacheReadiness::StaleForActiveSession
    );
}

#[test]
fn current_session_reconnect_reuses_valid_partial_cache() {
    let candles = series(vec![
        candle("2026-07-13", "09:31:00", 500.0),
        candle("2026-07-13", "10:15:00", 500.0),
    ]);
    assert!(matches!(
        assess_k1m_cache(
            &security(),
            Some(&candles),
            RsCacheSession::Active {
                trading_date: "2026-07-13".into(),
            },
        ),
        K1mCacheReadiness::Ready { .. }
    ));
}

#[test]
fn non_empty_partial_cache_is_not_ready_when_market_inactive() {
    let candles = series(vec![candle("2026-07-10", "09:31:00", 500.0)]);
    assert_eq!(
        assess_k1m_cache(&security(), Some(&candles), RsCacheSession::Inactive),
        K1mCacheReadiness::Incomplete
    );
}

#[test]
fn cache_missing_minute_zero_is_not_ready() {
    let candles = series(vec![
        candle("2026-07-10", "09:32:00", 500.0),
        candle("2026-07-10", "16:00:00", 500.0),
    ]);
    assert_eq!(
        assess_k1m_cache(&security(), Some(&candles), RsCacheSession::Inactive),
        K1mCacheReadiness::MissingOpen
    );
}

#[test]
fn cache_with_invalid_open_is_not_ready() {
    let candles = series(vec![
        candle("2026-07-10", "09:31:00", 0.0),
        candle("2026-07-10", "16:00:00", 500.0),
    ]);
    assert_eq!(
        assess_k1m_cache(&security(), Some(&candles), RsCacheSession::Inactive),
        K1mCacheReadiness::Invalid
    );
}

#[test]
fn unordered_cache_is_not_ready() {
    let candles = series(vec![
        candle("2026-07-10", "16:00:00", 500.0),
        candle("2026-07-10", "09:31:00", 500.0),
    ]);
    assert_eq!(
        assess_k1m_cache(&security(), Some(&candles), RsCacheSession::Inactive),
        K1mCacheReadiness::Incomplete
    );
}

#[test]
fn half_day_cache_can_be_ready() {
    let candles = series(vec![
        candle("2026-11-27", "09:31:00", 500.0),
        candle("2026-11-27", "13:00:00", 500.0),
    ]);
    assert!(matches!(
        assess_k1m_cache(&security(), Some(&candles), RsCacheSession::Inactive),
        K1mCacheReadiness::Ready { .. }
    ));
}

#[test]
fn readiness_does_not_use_calendar_today_only() {
    let candles = series(vec![
        candle("2026-07-10", "09:31:00", 500.0),
        candle("2026-07-10", "16:00:00", 500.0),
    ]);
    assert!(matches!(
        assess_k1m_cache(
            &security(),
            Some(&candles),
            RsCacheSession::UnknownSafelyInactive
        ),
        K1mCacheReadiness::Ready { .. }
    ));
}
