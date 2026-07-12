use super::model::TradingDate;

/// Regular US session: 09:30–15:59 (0–389).
pub const FIRST_SESSION_MINUTE_INDEX: u16 = 0;
pub const LAST_SESSION_MINUTE_INDEX: u16 = 389;

pub fn regular_session_minute_to_time(index: u16) -> Option<(u8, u8)> {
    if index > LAST_SESSION_MINUTE_INDEX {
        return None;
    }
    let total_minutes = 9 * 60 + 30 + index;
    Some(((total_minutes / 60) as u8, (total_minutes % 60) as u8))
}

/// Convert a `TradingDate` to a compact key for session comparison.
pub fn date_key(d: TradingDate) -> u32 {
    (d.year as u32) * 10_000 + (d.month as u32) * 100 + (d.day as u32)
}
