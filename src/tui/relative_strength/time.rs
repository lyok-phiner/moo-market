use super::model::{SessionMinute, TradingDate};

/// Regular US session: 09:30–15:59 (0–389).
pub const FIRST_SESSION_MINUTE_INDEX: u16 = 0;
pub const LAST_SESSION_MINUTE_INDEX: u16 = 389;

/// Convert `HH:MM` to a regular-session minute index.
/// Returns `Some(index)` for 09:30–15:59, `None` for outside.
pub fn minute_index_from_hhmm(hh: u8, mm: u8) -> Option<u16> {
    let total_minutes = hh as u16 * 60 + mm as u16;
    let open_minutes = 9 * 60 + 30;
    let close_minutes = 16 * 60;
    if total_minutes >= open_minutes && total_minutes < close_minutes {
        Some(total_minutes - open_minutes)
    } else {
        None
    }
}

/// Parse a `"yyyy-MM-dd HH:mm:ss"` timestamp into a `TradingDate` and optional session minute.
pub fn parse_update_time(ts: &str) -> Option<(TradingDate, Option<SessionMinute>)> {
    let ts = ts.trim();
    if ts.len() < 19 {
        return None;
    }
    let year: u16 = ts[0..4].parse().ok()?;
    let month: u8 = ts[5..7].parse().ok()?;
    let day: u8 = ts[8..10].parse().ok()?;
    let hour: u8 = ts[11..13].parse().ok()?;
    let minute: u8 = ts[14..16].parse().ok()?;

    let date = TradingDate { year, month, day };
    let index = minute_index_from_hhmm(hour, minute);
    let session_minute = index.map(|minute_index| SessionMinute {
        trading_date: date,
        minute_index,
    });
    Some((date, session_minute))
}

/// Convert a `TradingDate` to a compact key for session comparison.
pub fn date_key(d: TradingDate) -> u32 {
    (d.year as u32) * 10_000 + (d.month as u32) * 100 + (d.day as u32)
}

/// Check whether a minute boundary has elapsed relative to a given session minute.
pub fn has_minute_elapsed(
    _session_date: TradingDate,
    current_minute: u16,
    target_index: u16,
) -> bool {
    target_index <= current_minute
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minute_index_0930_is_zero() {
        assert_eq!(minute_index_from_hhmm(9, 30), Some(0));
    }

    #[test]
    fn minute_index_1559_is_389() {
        assert_eq!(minute_index_from_hhmm(15, 59), Some(389));
    }

    #[test]
    fn minute_index_1600_is_none() {
        assert_eq!(minute_index_from_hhmm(16, 0), None);
    }

    #[test]
    fn minute_index_0931_is_1() {
        assert_eq!(minute_index_from_hhmm(9, 31), Some(1));
    }

    #[test]
    fn minute_index_0929_is_none() {
        assert_eq!(minute_index_from_hhmm(9, 29), None);
    }

    #[test]
    fn parse_valid_timestamp() {
        let (date, sm) = parse_update_time("2026-07-10 09:30:00").unwrap();
        assert_eq!(date.year, 2026);
        assert_eq!(date.month, 7);
        assert_eq!(date.day, 10);
        assert_eq!(sm.unwrap().minute_index, 0);
    }

    #[test]
    fn parse_timestamp_1559() {
        let (_, sm) = parse_update_time("2026-07-10 15:59:59").unwrap();
        assert_eq!(sm.unwrap().minute_index, 389);
    }

    #[test]
    fn parse_timestamp_1600_no_minute() {
        let (_, sm) = parse_update_time("2026-07-10 16:00:00").unwrap();
        assert!(sm.is_none());
    }

    #[test]
    fn parse_timestamp_before_open() {
        let (_, sm) = parse_update_time("2026-07-10 09:29:59").unwrap();
        assert!(sm.is_none());
    }

    #[test]
    fn parse_timestamp_with_whitespace() {
        let (_, sm) = parse_update_time("  2026-07-10 09:30:00  ").unwrap();
        assert_eq!(sm.unwrap().minute_index, 0);
    }

    #[test]
    fn invalid_timestamp_rejected() {
        assert!(parse_update_time("not a timestamp").is_none());
        assert!(parse_update_time("").is_none());
        assert!(parse_update_time("2026-07-10").is_none());
    }

    #[test]
    fn date_key_same_date() {
        let a = TradingDate {
            year: 2026,
            month: 7,
            day: 10,
        };
        let b = TradingDate {
            year: 2026,
            month: 7,
            day: 10,
        };
        assert_eq!(date_key(a), date_key(b));
    }

    #[test]
    fn date_key_different_date() {
        let a = TradingDate {
            year: 2026,
            month: 7,
            day: 10,
        };
        let b = TradingDate {
            year: 2026,
            month: 7,
            day: 11,
        };
        assert_ne!(date_key(a), date_key(b));
    }
}
