// ---------------------------------------------------------------------------
// Timezone helpers (DST-aware ET)
// ---------------------------------------------------------------------------

use std::time::SystemTime;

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

/// Current US Eastern date as "YYYY-MM-DD" for session freshness decisions.
pub fn current_us_trading_date_string() -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let et = utc_to_et_timestamp(now.as_secs());
    unix_to_ymd(et)
}

/// Current UTC date as "YYYY-MM-DD" string from system time.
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
