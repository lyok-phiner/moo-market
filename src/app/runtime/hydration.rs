//! RS1m Phase 000P.1 — historical intraday reconstruction hydration.
//!
//! Pure conversion of the authoritative K_1M candle source (GetKL / UpdateKL)
//! into canonical completed `OneMinuteBar`s for the current session, reusing
//! `timeline_normalization` (the same ET session/slot semantics that drive the
//! price timeline) — no second timezone or session subsystem.
//!
//! The App layer fetches `CandlesView` (KlinePeriod::Min1) per tracked and
//! benchmark symbol, converts candles here (completed minutes only), and calls
//! `RSPipelineRuntime::hydrate_historical` to reconstruct the RS1m curve.

use crate::timeline_normalization::{map_slot, parse_timestamp, TimelineSessionSpec, TimelineSlot};
use chrono::TimeZone;
use chrono_tz::Tz;
use moo_domain::{CanonicalCandle, OneMinuteBar, SessionId, Symbol, UtcMillis};

/// Parse a MOOMOO K-line timestamp, accepting both `"YYYY-MM-DD HH:MM:SS"` and
/// `"YYYY-MM-DD HH:MM"` (minute precision — the exact K_1M format is not
/// guaranteed to include seconds). Returns exchange-local date, time, timestamp.
fn parse_candle_time(
    value: &str,
) -> Option<(chrono::NaiveDate, chrono::NaiveTime, chrono::DateTime<Tz>)> {
    if let Ok(parsed) = parse_timestamp(value) {
        return Some((
            parsed.exchange_date,
            parsed.exchange_time,
            parsed.exchange_datetime,
        ));
    }
    let naive = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M").ok()?;
    let local = chrono_tz::America::New_York
        .from_local_datetime(&naive)
        .single()?;
    Some((local.date_naive(), local.time(), local))
}

/// Why a candle cannot become a session bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HydrationReject {
    Parse,
    CrossSession,
    OutsideSession,
    InvalidSlot,
    InvalidBar,
}

impl std::fmt::Display for HydrationReject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse => write!(f, "candle timestamp/price parse failure"),
            Self::CrossSession => write!(f, "candle belongs to a different session"),
            Self::OutsideSession => write!(f, "candle outside the regular session"),
            Self::InvalidSlot => write!(f, "candle minute outside the session grid"),
            Self::InvalidBar => write!(f, "candle fails OneMinuteBar validation"),
        }
    }
}

/// Convert one K_1M candle into a canonical session `OneMinuteBar`.
///
/// Returns the bar and its session minute index. Rejects non-session, malformed
/// and OHLC-inconsistent candles (the same validation as live bars).
///
/// Convert one vendor K_1M view into the canonical candle domain model.
///
/// This preserves numeric OHLCV and optional turnover while reusing the same
/// exchange-local session/minute mapping as RS hydration.
pub fn candle_to_canonical_candle(
    security: &crate::Security,
    candle: &crate::CandleView,
    session: SessionId,
) -> Result<CanonicalCandle, HydrationReject> {
    candle_to_canonical_candle_for_period(security, candle, session, crate::KlinePeriod::Min1)
}

pub fn candle_to_canonical_candle_for_period(
    security: &crate::Security,
    candle: &crate::CandleView,
    session: SessionId,
    period: crate::KlinePeriod,
) -> Result<CanonicalCandle, HydrationReject> {
    let (candle_date, candle_time, candle_ts) =
        parse_candle_time(&candle.time).ok_or(HydrationReject::Parse)?;
    let session_date = chrono::NaiveDate::from_ymd_opt(
        session.market_date.year,
        session.market_date.month as u32,
        session.market_date.day as u32,
    )
    .ok_or(HydrationReject::InvalidBar)?;
    if candle_date != session_date {
        return Err(HydrationReject::CrossSession);
    }
    let spec = TimelineSessionSpec::for_date(candle_date);
    // Moomoo intraday K-line labels are closing-minute timestamps: the first
    // RTH K_1M candle is labelled 09:31 and represents the 09:30 start-minute
    // slot; a K_3M candle is labelled by the close of its 3-minute interval
    // (first 09:33, last 16:00). Normalize the vendor closing label to the
    // product's interval-START grid before applying the shared session mapper.
    //
    // The shift amount is the single source of truth in
    // timeline_normalization::{MIN1,MIN3}_CLOSING_LABEL_SHIFT_MINUTES and is the
    // same policy the daemon's filter/current-slot math uses.
    let normalized_timestamp = if candle_time >= chrono::NaiveTime::from_hms_opt(9, 31, 0).unwrap()
        && candle_time <= chrono::NaiveTime::from_hms_opt(16, 0, 0).unwrap()
    {
        let shift_minutes = match period {
            crate::KlinePeriod::Min3 => {
                crate::timeline_normalization::MIN3_CLOSING_LABEL_SHIFT_MINUTES
            }
            _ => crate::timeline_normalization::MIN1_CLOSING_LABEL_SHIFT_MINUTES,
        };
        candle_ts - chrono::Duration::minutes(shift_minutes as i64)
    } else {
        candle_ts
    };
    let parsed_for_slot = crate::timeline_normalization::ParsedTimelineTimestamp {
        exchange_datetime: normalized_timestamp,
        exchange_date: normalized_timestamp.date_naive(),
        exchange_time: normalized_timestamp.time(),
    };
    let slot = map_slot(&parsed_for_slot, &spec).map_err(|_| HydrationReject::OutsideSession)?;
    let open = candle
        .open
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    let high = candle
        .high
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    let low = candle
        .low
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    let close = candle
        .close
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    if candle.volume < 0 {
        return Err(HydrationReject::InvalidBar);
    }
    let symbol = Symbol::parse_qualified(crate::api::helpers::format_symbol(security))
        .map_err(|_| HydrationReject::InvalidBar)?;
    CanonicalCandle::try_new(
        symbol,
        session,
        moo_domain::MinuteIndex::try_new(slot.index).map_err(|_| HydrationReject::InvalidBar)?,
        open,
        high,
        low,
        close,
        candle.volume as u64,
        candle
            .turnover
            .as_deref()
            .map(str::parse::<f64>)
            .transpose()
            .map_err(|_| HydrationReject::Parse)?,
    )
    .map_err(|_| HydrationReject::InvalidBar)
}

pub fn candle_to_one_minute_bar(
    security: &crate::Security,
    candle: &crate::CandleView,
    session: SessionId,
) -> Result<(OneMinuteBar, u16), HydrationReject> {
    let (candle_date, candle_time, candle_ts) =
        parse_candle_time(&candle.time).ok_or(HydrationReject::Parse)?;
    let session_date = chrono::NaiveDate::from_ymd_opt(
        session.market_date.year,
        session.market_date.month as u32,
        session.market_date.day as u32,
    )
    .ok_or(HydrationReject::InvalidBar)?;
    if candle_date != session_date {
        return Err(HydrationReject::CrossSession);
    }
    let spec = TimelineSessionSpec::for_date(candle_date);
    let parsed_for_slot = crate::timeline_normalization::ParsedTimelineTimestamp {
        exchange_datetime: candle_ts,
        exchange_date: candle_date,
        exchange_time: candle_time,
    };
    let slot: TimelineSlot =
        map_slot(&parsed_for_slot, &spec).map_err(|_| HydrationReject::OutsideSession)?;

    let open = candle
        .open
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    let high = candle
        .high
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    let low = candle
        .low
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    let close = candle
        .close
        .parse::<f64>()
        .map_err(|_| HydrationReject::Parse)?;
    if candle.volume < 0 {
        return Err(HydrationReject::InvalidBar);
    }

    let minute_ts = UtcMillis::from_unix_millis(
        slot.timestamp
            .with_timezone(&chrono::Utc)
            .timestamp_millis(),
    );
    let symbol = Symbol::parse_qualified(crate::api::helpers::format_symbol(security))
        .map_err(|_| HydrationReject::InvalidBar)?;
    let label = format!(
        "{:04}-{:02}-{:02}",
        session.market_date.year, session.market_date.month, session.market_date.day
    );
    let bar = OneMinuteBar::try_new(
        symbol,
        minute_ts,
        label,
        open,
        high,
        low,
        close,
        candle.volume,
    )
    .map_err(|_| HydrationReject::InvalidBar)?;
    Ok((bar, slot.index))
}

/// Session minute of the current wall-clock time, if inside the session.
/// Used to exclude the incomplete current minute from reconstruction.
pub fn current_session_minute(session: SessionId) -> Option<u16> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as i64;
    moo_domain::MinuteIndex::from_session_timestamp(session, UtcMillis::from_unix_millis(now_ms))
        .ok()
        .map(|idx| idx.value())
}

/// Filter a converted candle: keep only completed minutes (strictly before the
/// current session minute when inside the session; after hours everything is
/// completed). This prevents reconstructing the in-progress minute.
pub fn is_completed_slot(slot_minute: u16, current: Option<u16>) -> bool {
    match current {
        Some(current_minute) => slot_minute < current_minute,
        None => true, // outside the session (e.g. after hours): all are completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CandleView;
    use moo_domain::{MarketDate as Md, MinuteIndex, SessionId};

    fn session() -> SessionId {
        SessionId::new(Md::new(2024, 1, 2))
    }

    fn candle(time: &str, open: &str, high: &str, low: &str, close: &str) -> CandleView {
        CandleView {
            is_blank: false,
            time: time.into(),
            open: open.into(),
            high: high.into(),
            low: low.into(),
            close: close.into(),
            volume: 100,
            turnover: None,
        }
    }

    #[test]
    fn vendor_closing_minute_label_maps_first_rth_candle_to_minute_zero() {
        let sec = crate::Security::new(crate::Market::Us, "AAPL");
        let c = candle("2024-01-02 09:31:00", "100.0", "101.0", "99.0", "100.5");
        let canonical = candle_to_canonical_candle(&sec, &c, session()).unwrap();
        assert_eq!(canonical.minute.value(), 0);
    }

    #[test]
    fn valid_candle_maps_to_session_minute() {
        let sec = crate::Security::new(crate::Market::Us, "AAPL");
        let c = candle(
            "2024-01-02 10:00:00",
            "100.000000",
            "101.000000",
            "99.500000",
            "100.750000",
        );
        let (bar, minute) = candle_to_one_minute_bar(&sec, &c, session()).unwrap();
        assert_eq!(minute, 30, "10:00 ET is session minute 30");
        assert_eq!(bar.open, 100.0);
        assert_eq!(bar.close, 100.75);
        let idx = MinuteIndex::from_session_timestamp(session(), bar.minute_ts).unwrap();
        assert_eq!(idx.value(), 30);
    }

    #[test]
    fn minute_precision_timestamp_converts() {
        // MOOMOO K_1M timestamps may omit seconds.
        let sec = crate::Security::new(crate::Market::Us, "AAPL");
        let c = candle(
            "2024-01-02 10:00",
            "100.000000",
            "101.000000",
            "99.500000",
            "100.750000",
        );
        let (bar, minute) = candle_to_one_minute_bar(&sec, &c, session()).unwrap();
        assert_eq!(minute, 30);
        assert_eq!(bar.close, 100.75);
        assert_eq!(
            MinuteIndex::from_session_timestamp(session(), bar.minute_ts)
                .unwrap()
                .value(),
            30
        );
    }

    #[test]
    fn cross_session_candle_rejected() {
        let sec = crate::Security::new(crate::Market::Us, "AAPL");
        let c = candle("2024-01-03 10:00:00", "100.0", "101.0", "99.0", "100.5");
        assert_eq!(
            candle_to_one_minute_bar(&sec, &c, session()),
            Err(HydrationReject::CrossSession)
        );
    }

    #[test]
    fn outside_session_candle_rejected() {
        let sec = crate::Security::new(crate::Market::Us, "AAPL");
        let c = candle("2024-01-02 09:00:00", "100.0", "101.0", "99.0", "100.5");
        assert_eq!(
            candle_to_one_minute_bar(&sec, &c, session()),
            Err(HydrationReject::OutsideSession)
        );
        let after = candle("2024-01-02 16:00:00", "100.0", "101.0", "99.0", "100.5");
        assert_eq!(
            candle_to_one_minute_bar(&sec, &after, session()),
            Err(HydrationReject::OutsideSession)
        );
    }

    #[test]
    fn malformed_candle_rejected() {
        let sec = crate::Security::new(crate::Market::Us, "AAPL");
        let bad_price = candle("2024-01-02 10:00:00", "abc", "101.0", "99.0", "100.5");
        assert_eq!(
            candle_to_one_minute_bar(&sec, &bad_price, session()),
            Err(HydrationReject::Parse)
        );
        let bad_ohlc = candle("2024-01-02 10:00:00", "100.0", "90.0", "99.0", "100.5");
        assert_eq!(
            candle_to_one_minute_bar(&sec, &bad_ohlc, session()),
            Err(HydrationReject::InvalidBar)
        );
    }

    #[test]
    fn incomplete_current_minute_not_reconstructed() {
        // During the session, the current minute is excluded.
        assert!(
            !is_completed_slot(30, Some(30)),
            "current minute is not completed"
        );
        assert!(
            is_completed_slot(29, Some(30)),
            "elapsed minutes are completed"
        );
        // After hours (no current session minute) everything is completed.
        assert!(
            is_completed_slot(300, None),
            "after hours: all minutes completed"
        );
        assert!(is_completed_slot(389, None));
    }
}
