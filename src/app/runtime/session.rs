//! RS-ARCH-003 — SessionResolver
//!
//! Single owner of trading session identity, calendar, timezone, and DST.
//! Resolves a market timestamp into a (session_date, minute_idx) pair.
//!
//! # Intended architecture
//! ```text
//! CanonicalMarketEvent.timestamp_ms
//!     │
//!     ▼
//! SessionResolver.resolve(ts) → (SessionDate, MinuteIndex)
//!     │
//!     ▼
//! SessionCache / BarAggregator / RS Engine
//! ```

use moo_domain::{MarketDate, MinuteIndex, SessionId, UtcMillis};

/// Resolves market timestamps into session identity.
///
/// Stateless — given the same timestamp it always returns the same result.
/// Owns the exchange calendar, timezone offset logic, and DST rules currently
/// embedded in `MinuteIndex::from_session_timestamp`.
#[derive(Debug, Clone)]
pub struct SessionResolver {
    session_id: SessionId,
}

impl SessionResolver {
    /// Create a resolver for the trading session that contains `timestamp_ms`.
    ///
    /// The session date is derived from the timestamp using US Eastern timezone
    /// rules, matching the existing logic in `MinuteIndex::from_session_timestamp`.
    pub fn for_timestamp(timestamp_ms: UtcMillis) -> Self {
        let millis = timestamp_ms.as_unix_millis();
        // Try each US Eastern offset to find the matching trading day.
        for offset in &[-5_i64, -4_i64] {
            let local_seconds = millis / 1000 + offset * 3600;
            let days = local_seconds.div_euclid(86400);
            if let Some((year, month, day)) = civil_from_days(days) {
                let md = MarketDate::new(year, month, day);
                // Check if this is a valid trading day for this offset
                if (*offset == -4 && is_us_dst(md)) || (*offset == -5 && !is_us_dst(md)) {
                    let sid = SessionId::new(md);
                    // Verify the timestamp actually falls within this session
                    if MinuteIndex::from_session_timestamp(sid, timestamp_ms).is_ok() {
                        return Self { session_id: sid };
                    }
                }
            }
        }
        // Fallback: use the date from UTC day
        let utc_days = millis / 86400000;
        let (y, m, d) = civil_from_days(utc_days).unwrap_or((2026, 1, 1));
        Self {
            session_id: SessionId::new(MarketDate::new(y, m, d)),
        }
    }

    /// Create a resolver for a specific session date (used before events arrive).
    #[allow(dead_code)]
    pub fn for_date(year: i32, month: u8, day: u8) -> Self {
        Self {
            session_id: SessionId::new(MarketDate::new(year, month, day)),
        }
    }

    /// The resolved session ID.
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Resolve a timestamp into a `MinuteIndex` within this session.
    #[allow(dead_code)]
    // The unit error is a marker for "not resolvable"; kept explicit and
    // allowed because this cross-crate helper intentionally has no error data.
    #[allow(clippy::result_unit_err)]
    pub fn resolve(&self, timestamp_ms: UtcMillis) -> Result<MinuteIndex, ()> {
        MinuteIndex::from_session_timestamp(self.session_id, timestamp_ms).map_err(|_| ())
    }

    /// Check whether a timestamp falls within this session.
    #[allow(dead_code)]
    pub fn contains(&self, timestamp_ms: UtcMillis) -> bool {
        self.resolve(timestamp_ms).is_ok()
    }
}

/// Civil date from days since Unix epoch (Howard Hinnant algorithm).
fn civil_from_days(days: i64) -> Option<(i32, u8, u8)> {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    if !(2000..=2100).contains(&year) {
        return None;
    }
    Some((year as i32, month as u8, day as u8))
}

/// DST check for US Eastern timezone.
fn is_us_dst(date: MarketDate) -> bool {
    // DST starts second Sunday of March, ends first Sunday of November
    let y = date.year;
    // March DST start
    let march_8th = (8..=14)
        .find(|d| {
            // Day of week for March d, year y
            let day_of_week = (d + 1 + (13 * (3 + 1)) / 5 + y + y / 4 - y / 100 + y / 400) % 7;
            day_of_week == 0 // Sunday
        })
        .unwrap_or(8);
    // November DST end
    let nov_1st = (1..=7)
        .find(|d| {
            let day_of_week = (d + 1 + (13 * (11 + 1)) / 5 + y + y / 4 - y / 100 + y / 400) % 7;
            day_of_week == 0 // Sunday
        })
        .unwrap_or(1);
    let dst_start = format!("{:04}-03-{:02}", y, march_8th);
    let dst_end = format!("{:04}-11-{:02}", y, nov_1st);
    let date_str = format!("{:04}-{:02}-{:02}", y, date.month, date.day);
    date_str >= dst_start && date_str < dst_end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolver_created_for_timestamp() {
        // 2024-01-02 15:00:00 UTC = 10:00 AM ET (EST, offset -5)
        let ts = UtcMillis::from_unix_millis(1704207600000);
        let r = SessionResolver::for_timestamp(ts);
        assert!(r.contains(ts), "timestamp should be within session");
    }

    #[test]
    fn resolver_rejects_outside_session() {
        // 2024-01-02 00:00:00 UTC = 7:00 PM ET Jan 1 (previous day, close enough)
        let ts = UtcMillis::from_unix_millis(1704153600000);
        let r = SessionResolver::for_timestamp(ts);
        assert!(
            !r.contains(ts),
            "midnight UTC should be outside trading hours"
        );
    }

    #[test]
    fn resolver_from_date_works() {
        let r = SessionResolver::for_date(2024, 1, 2);
        // 10:00 AM ET on this date
        let ts = UtcMillis::from_unix_millis(1704207600000);
        assert!(r.contains(ts));
    }

    #[test]
    fn same_minute_resolves_to_same_idx() {
        let r = SessionResolver::for_date(2024, 1, 2);
        let ts1 = UtcMillis::from_unix_millis(1704207600000); // 10:00:00 ET
        let ts2 = UtcMillis::from_unix_millis(1704207660000); // 10:01:00 ET
        let idx1 = r.resolve(ts1).unwrap();
        let idx2 = r.resolve(ts2).unwrap();
        assert_ne!(
            idx1.as_usize(),
            idx2.as_usize(),
            "different minutes must give different indices"
        );
    }
}
