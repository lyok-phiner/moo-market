//! Daemon runtime policy: market session detection and configuration boundary.
//!
//! This module defines the daemon's runtime policy for market session state,
//! which determines whether live subscription or historical data fetch is used.
//!
//! The policy is testable with injected time values and does not require OpenD.

use std::time::SystemTime;

/// Market session policy: determines whether the relevant market is open.
///
/// Current implementation:
/// - US market only (ET timezone, simplified heuristic)
/// - Monday–Friday, 09:30–16:00 ET = open
/// - All other times = closed
///
/// Known limitations:
/// - Not holiday-aware (no exchange calendar).
/// - No daylight saving time adjustment.
/// - Only US market supported.
#[derive(Debug, Clone)]
pub struct MarketSessionPolicy {
    /// Time zone offset from UTC in hours. US Eastern = -5 (EST) or -4 (EDT).
    pub utc_offset_hours: i32,
}

impl Default for MarketSessionPolicy {
    fn default() -> Self {
        Self {
            // US Eastern Time (EST, without DST adjustment)
            utc_offset_hours: -5,
        }
    }
}

impl MarketSessionPolicy {
    /// Create a new policy with the given UTC offset.
    pub fn new(utc_offset_hours: i32) -> Self {
        Self { utc_offset_hours }
    }

    /// Determine whether the market is open at the given system time.
    /// `now` is seconds since Unix epoch.
    pub fn is_open_at(&self, now_secs: u64) -> bool {
        let adjusted = if self.utc_offset_hours >= 0 {
            now_secs + (self.utc_offset_hours as u64) * 3600
        } else {
            now_secs - ((-self.utc_offset_hours) as u64) * 3600
        };

        // Days since Unix epoch in the target timezone
        let local_days = adjusted / 86400;
        // Day of week: 1970-01-01 was Thursday (4), so add 4 and mod 7
        // 0=Sunday, 1=Monday, ..., 6=Saturday
        let day_of_week = ((local_days + 4) % 7) as u32;

        // Weekend check: Saturday (6) or Sunday (0)
        if day_of_week == 0 || day_of_week == 6 {
            return false;
        }

        // Time of day in seconds since midnight in target timezone
        let time_of_day_secs = adjusted % 86400;
        // US market open: 09:30 ET = 34200 seconds, close: 16:00 ET = 57600 seconds
        let open_secs = 9 * 3600 + 30 * 60; // 09:30
        let close_secs = 16 * 3600; // 16:00

        time_of_day_secs >= open_secs && time_of_day_secs < close_secs
    }

    /// Determine whether the market is open right now.
    pub fn is_open(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        self.is_open_at(now.as_secs())
    }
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
}
