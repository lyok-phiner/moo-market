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
