use super::model::TradingDate;

/// Regular US session: 09:30–15:59 (0–389).
pub const FIRST_SESSION_MINUTE_INDEX: u16 = 0;
pub const LAST_SESSION_MINUTE_INDEX: u16 = 389;

/// Convert a `TradingDate` to a compact key for session comparison.
pub fn date_key(d: TradingDate) -> u32 {
    (d.year as u32) * 10_000 + (d.month as u32) * 100 + (d.day as u32)
}
