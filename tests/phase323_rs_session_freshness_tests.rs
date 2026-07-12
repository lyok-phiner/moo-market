use std::collections::VecDeque;

use moo::{
    daemon::{
        kline_cache::KlineCandle,
        rs_cache_readiness::{
            assess_k1m_cache, eastern_session_context, session_from_market_state,
            EasternSessionBoundary, K1mCacheReadiness, RsCacheSession,
        },
    },
    KlinePeriod, Market, MarketStateKind, Security,
};

fn sec(code: &str) -> Security {
    Security::new(Market::Us, code)
}

fn candles(code: &str, date: &str, end: &str) -> VecDeque<KlineCandle> {
    ["09:31:00", end]
        .into_iter()
        .map(|time| KlineCandle {
            security: sec(code),
            interval: KlinePeriod::Min1,
            time_key: format!("{date} {time}"),
            open: 100.0,
            high: 101.0,
            low: 99.0,
            close: 100.5,
            volume: None,
            turnover: None,
            is_blank: false,
            update_time: None,
        })
        .collect()
}

#[test]
fn halted_current_session_rejects_prior_session_cache() {
    assert_eq!(
        assess_k1m_cache(
            &sec("QQQ"),
            Some(&candles("QQQ", "2026-07-10", "16:00:00")),
            RsCacheSession::HaltedDuringActiveSession {
                trading_date: "2026-07-13".into(),
            },
        ),
        K1mCacheReadiness::StaleForActiveSession
    );
}

#[test]
fn halted_current_session_accepts_current_date_cache_with_open() {
    assert!(matches!(
        assess_k1m_cache(
            &sec("QQQ"),
            Some(&candles("QQQ", "2026-07-13", "10:15:00")),
            RsCacheSession::HaltedDuringActiveSession {
                trading_date: "2026-07-13".into(),
            },
        ),
        K1mCacheReadiness::Ready { .. }
    ));
}

#[test]
fn unknown_state_during_regular_hours_rejects_prior_session_cache() {
    assert_eq!(
        assess_k1m_cache(
            &sec("QQQ"),
            Some(&candles("QQQ", "2026-07-10", "16:00:00")),
            RsCacheSession::UnknownPotentiallyActive {
                eastern_date: "2026-07-13".into(),
            },
        ),
        K1mCacheReadiness::StaleForActiveSession
    );
}

#[test]
fn unknown_state_outside_regular_hours_can_reuse_completed_cache() {
    assert!(matches!(
        assess_k1m_cache(
            &sec("QQQ"),
            Some(&candles("QQQ", "2026-07-10", "16:00:00")),
            RsCacheSession::UnknownSafelyInactive,
        ),
        K1mCacheReadiness::Ready { .. }
    ));
}

#[test]
fn unknown_state_does_not_assume_weekday_is_trading_day() {
    let saturday_noon_utc = 1_784_376_000;
    let context = eastern_session_context(saturday_noon_utc);
    assert!(!context.potentially_active());
    assert_eq!(
        session_from_market_state(None, &context),
        RsCacheSession::UnknownSafelyInactive
    );
}

#[test]
fn halted_mapping_depends_on_active_window() {
    let active = moo::daemon::rs_cache_readiness::EasternSessionContext {
        date: "2026-07-13".into(),
        time: "10:00:00".into(),
        boundary: EasternSessionBoundary::RegularSession,
    };
    let inactive = moo::daemon::rs_cache_readiness::EasternSessionContext {
        date: "2026-07-13".into(),
        time: "18:00:00".into(),
        boundary: EasternSessionBoundary::SafelyInactive,
    };
    assert!(matches!(
        session_from_market_state(Some(&MarketStateKind::Halted), &active),
        RsCacheSession::HaltedDuringActiveSession { .. }
    ));
    assert_eq!(
        session_from_market_state(Some(&MarketStateKind::Halted), &inactive),
        RsCacheSession::Inactive
    );
}
