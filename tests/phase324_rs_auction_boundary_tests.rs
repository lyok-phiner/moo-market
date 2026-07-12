use moo::{
    daemon::rs_cache_readiness::{
        eastern_session_context, session_from_market_state, EasternSessionBoundary, RsCacheSession,
    },
    MarketStateKind,
};

fn utc_for_et(hour: u64, minute: u64, second: u64) -> u64 {
    // 2026-07-13 is EDT (UTC-4). Midnight UTC for the date plus ET time + 4h.
    1_783_900_800 + (hour + 4) * 3_600 + minute * 60 + second
}

#[test]
fn unknown_at_0929_during_opening_window_is_potentially_active() {
    let context = eastern_session_context(utc_for_et(9, 29, 0));
    assert_eq!(
        context.boundary,
        EasternSessionBoundary::PotentialOpeningAuction
    );
    assert!(matches!(
        session_from_market_state(None, &context),
        RsCacheSession::UnknownPotentiallyActive { .. }
    ));
}

#[test]
fn unknown_at_0930_is_potentially_active() {
    let context = eastern_session_context(utc_for_et(9, 30, 0));
    assert_eq!(context.boundary, EasternSessionBoundary::RegularSession);
    assert!(context.potentially_active());
}

#[test]
fn unknown_at_155959_is_potentially_active() {
    let context = eastern_session_context(utc_for_et(15, 59, 59));
    assert_eq!(context.boundary, EasternSessionBoundary::RegularSession);
}

#[test]
fn unknown_at_160000_is_potentially_active() {
    let context = eastern_session_context(utc_for_et(16, 0, 0));
    assert_eq!(
        context.boundary,
        EasternSessionBoundary::PotentialClosingAuction
    );
    assert!(matches!(
        session_from_market_state(Some(&MarketStateKind::Unavailable), &context),
        RsCacheSession::UnknownPotentiallyActive { .. }
    ));
}

#[test]
fn unknown_during_closing_grace_is_potentially_active() {
    let context = eastern_session_context(utc_for_et(16, 4, 59));
    assert_eq!(
        context.boundary,
        EasternSessionBoundary::PotentialClosingAuction
    );
}

#[test]
fn unknown_after_closing_grace_is_safely_inactive() {
    let context = eastern_session_context(utc_for_et(16, 5, 1));
    assert_eq!(context.boundary, EasternSessionBoundary::SafelyInactive);
    assert_eq!(
        session_from_market_state(None, &context),
        RsCacheSession::UnknownSafelyInactive
    );
}

#[test]
fn auction_state_overrides_clock_window() {
    let context = eastern_session_context(utc_for_et(18, 0, 0));
    assert_eq!(context.boundary, EasternSessionBoundary::SafelyInactive);
    assert!(matches!(
        session_from_market_state(Some(&MarketStateKind::Auction), &context),
        RsCacheSession::Active { .. }
    ));
}

#[test]
fn explicit_closed_overrides_fallback_window() {
    let context = eastern_session_context(utc_for_et(15, 59, 0));
    assert_eq!(
        session_from_market_state(Some(&MarketStateKind::Closed), &context),
        RsCacheSession::Inactive
    );
}

#[test]
fn weekday_holiday_unknown_during_session_fails_closed() {
    let context = eastern_session_context(utc_for_et(10, 0, 0));
    assert!(matches!(
        session_from_market_state(Some(&MarketStateKind::Unknown(999)), &context),
        RsCacheSession::UnknownPotentiallyActive { .. }
    ));
}

#[test]
fn weekend_unknown_remains_safely_inactive() {
    let saturday_noon_utc = 1_784_376_000;
    let context = eastern_session_context(saturday_noon_utc);
    assert_eq!(context.boundary, EasternSessionBoundary::SafelyInactive);
    assert_eq!(
        session_from_market_state(None, &context),
        RsCacheSession::UnknownSafelyInactive
    );
}
