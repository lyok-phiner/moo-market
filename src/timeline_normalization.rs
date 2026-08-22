//! Production-owned US RTH, one-minute Timeline date and normalization semantics.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::America::New_York;

use crate::{CandleView, Security, TimelinePointView};
use moo_domain::{CanonicalOhlcvBar, SessionId, UtcMillis};

pub const TIMELINE_TIMEZONE: &str = "America/New_York";
pub const RTH_EXPECTED_SLOTS: usize = 390;
pub const US_HALF_DAY_EXPECTED_SLOTS: usize = 210;

fn is_us_half_day(date: NaiveDate) -> bool {
    matches!((date.month(), date.day()), (11, 27) | (12, 24))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineDateSelection {
    Explicit(NaiveDate),
    Latest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateCandidateSequence {
    pub requested: TimelineDateSelection,
    pub timezone: &'static str,
    pub candidates: Vec<NaiveDate>,
}

pub trait TimelineClock {
    fn now_utc(&self) -> DateTime<Utc>;
}

#[derive(Debug, Clone, Copy)]
pub struct SystemTimelineClock;

impl TimelineClock for SystemTimelineClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

pub fn date_candidates<C: TimelineClock>(
    selection: TimelineDateSelection,
    clock: &C,
) -> DateCandidateSequence {
    let candidates = match selection {
        TimelineDateSelection::Explicit(date) => vec![date],
        TimelineDateSelection::Latest => {
            let date = clock.now_utc().with_timezone(&New_York).date_naive();
            // 000P.5: weekend requests are guaranteed-empty RPCs that only
            // consume the K_1M history budget (OpenD: 60/30s). Emit only
            // weekdays, newest first, up to the same 10-day lookback window.
            (0..10)
                .map(|days| date - Duration::days(days))
                .filter(|d| {
                    let wd = d.weekday().num_days_from_monday();
                    wd < 5
                })
                .collect()
        }
    };
    DateCandidateSequence {
        requested: selection,
        timezone: TIMELINE_TIMEZONE,
        candidates,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineSessionSpec {
    pub timezone: &'static str,
    pub open: NaiveTime,
    pub close: NaiveTime,
    pub interval_minutes: u32,
    pub expected_slots: usize,
}

impl TimelineSessionSpec {
    pub fn us_rth() -> Self {
        Self::for_date(NaiveDate::from_ymd_opt(2026, 1, 2).unwrap())
    }

    /// Return the NYSE regular session contract for a calendar date.
    ///
    /// This is deliberately a pure calendar model: the daemon remains the
    /// owner of session metadata and no renderer infers session length.
    pub fn for_date(date: NaiveDate) -> Self {
        let half_day = is_us_half_day(date);
        Self {
            timezone: TIMELINE_TIMEZONE,
            open: NaiveTime::from_hms_opt(9, 30, 0).unwrap(),
            close: if half_day {
                NaiveTime::from_hms_opt(13, 0, 0).unwrap()
            } else {
                NaiveTime::from_hms_opt(16, 0, 0).unwrap()
            },
            interval_minutes: 1,
            expected_slots: if half_day {
                US_HALF_DAY_EXPECTED_SLOTS
            } else {
                RTH_EXPECTED_SLOTS
            },
        }
    }

    pub fn validate(&self) -> Result<(), TimelineNormalizationError> {
        let duration = (self.close - self.open).num_minutes();
        if self.timezone != TIMELINE_TIMEZONE
            || self.interval_minutes != 1
            || !matches!(
                self.expected_slots,
                RTH_EXPECTED_SLOTS | US_HALF_DAY_EXPECTED_SLOTS
            )
            || duration != self.expected_slots as i64
            || self.open != NaiveTime::from_hms_opt(9, 30, 0).unwrap()
        {
            return Err(TimelineNormalizationError::InvalidSessionSpec);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTimelineTimestamp {
    pub exchange_datetime: DateTime<chrono_tz::Tz>,
    pub exchange_date: NaiveDate,
    pub exchange_time: NaiveTime,
}

pub fn parse_timestamp(value: &str) -> Result<ParsedTimelineTimestamp, TimelineNormalizationError> {
    let naive = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
        .map_err(|_| TimelineNormalizationError::UnsupportedTimestampFormat)?;
    let local = New_York.from_local_datetime(&naive);
    let exchange_datetime = local
        .single()
        .ok_or(TimelineNormalizationError::UnsupportedTimestampFormat)?;
    Ok(ParsedTimelineTimestamp {
        exchange_date: exchange_datetime.date_naive(),
        exchange_time: exchange_datetime.time(),
        exchange_datetime,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineSlot {
    pub index: u16,
    pub timestamp: DateTime<chrono_tz::Tz>,
}

pub fn map_slot(
    parsed: &ParsedTimelineTimestamp,
    session: &TimelineSessionSpec,
) -> Result<TimelineSlot, RejectionReason> {
    if parsed.exchange_time < session.open || parsed.exchange_time >= session.close {
        return Err(RejectionReason::OutsideSession);
    }
    let minutes = (parsed.exchange_time.hour() * 60 + parsed.exchange_time.minute()) as i32
        - (session.open.hour() * 60 + session.open.minute()) as i32;
    if !(0..session.expected_slots as i32).contains(&minutes) {
        return Err(RejectionReason::InvalidSlot);
    }
    Ok(TimelineSlot {
        index: minutes as u16,
        timestamp: parsed.exchange_datetime,
    })
}

/// US RTH intraday K-line closing-label policy.
///
/// Moomoo labels intraday K-lines by their **closing** minute. To recover the
/// canonical interval **start**, shift the closing label back by the period's
/// own duration. This is the single source of truth for the shift amount; both
/// timestamp normalization (hydration) and the daemon's session/filter slot math
/// derive from the same constants below.
pub const MIN1_CLOSING_LABEL_SHIFT_MINUTES: i32 = 1;
pub const MIN3_CLOSING_LABEL_SHIFT_MINUTES: i32 = 3;

/// Map a US-Eastern session **minute offset from the 09:30 RTH open** of a native
/// Min3 closing label to the canonical Min3 interval-**start** slot (0..=129).
///
/// A native label at minute `m` closes interval `[m-3, m)`; its canonical start is
/// `m-3`, so the slot is `(m-3)/3`:
/// ```text
/// 09:33 label (m=3)  -> 09:30 start -> slot 0
/// 09:36 label (m=6)  -> 09:33 start -> slot 1
/// 15:57 label (m=387)-> 15:54 start -> slot 128
/// 16:00 label (m=390)-> 15:57 start -> slot 129
/// ```
/// Pre-open session minutes return `None`; the `.min(129)` is only a defensive
/// upper bound after correct normalization (a genuine 16:00 label lands on 129,
/// not a clamped overflow).
pub fn min3_slot_from_session_minutes(session_minutes: i32) -> Option<u16> {
    (session_minutes >= 0)
        .then(|| ((session_minutes - MIN3_CLOSING_LABEL_SHIFT_MINUTES).max(0) / 3).min(129) as u16)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RejectionReason {
    InvalidTimestamp,
    WrongDate,
    OutsideSession,
    InvalidClose,
    NonFiniteClose,
    InvalidSlot,
    DuplicateSuperseded,
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum TimelineNormalizationError {
    #[error("invalid session specification")]
    InvalidSessionSpec,
    #[error("unsupported timestamp format")]
    UnsupportedTimestampFormat,
    #[error("no valid bars")]
    NoValidBars,
    #[error("normalization invariant failed")]
    InternalInvariant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineNormalizationEvidence {
    pub input_count: usize,
    pub parsed_count: usize,
    pub accepted_count: usize,
    pub rejected_count: usize,
    pub duplicate_count: usize,
    pub expected_slot_count: usize,
    pub present_slot_count: usize,
    pub missing_slot_count: usize,
    pub first_timestamp: Option<String>,
    pub last_timestamp: Option<String>,
    pub rejection_counts: BTreeMap<RejectionReason, usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimelineNormalizedPoint {
    pub slot: u16,
    pub timestamp: DateTime<chrono_tz::Tz>,
    pub bar: CanonicalOhlcvBar,
    pub timeline_point: TimelinePointView,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimelineNormalizationResult {
    pub symbol: Security,
    pub selected_date: NaiveDate,
    pub session: TimelineSessionSpec,
    pub points: Vec<TimelineNormalizedPoint>,
    pub bars: Vec<CanonicalOhlcvBar>,
    pub evidence: TimelineNormalizationEvidence,
}

pub fn normalize_timeline_bars(
    request: &TimelineNormalizationRequest<'_>,
) -> Result<TimelineNormalizationResult, TimelineNormalizationError> {
    request.session.validate()?;
    let mut rejection_counts = BTreeMap::new();
    let mut parsed_count = 0;
    let mut by_slot = BTreeMap::new();
    let mut duplicate_count = 0;
    for bar in request.bars {
        let parsed = match parse_timestamp(&bar.time) {
            Ok(value) => {
                parsed_count += 1;
                value
            }
            Err(_) => {
                *rejection_counts
                    .entry(RejectionReason::InvalidTimestamp)
                    .or_default() += 1;
                continue;
            }
        };
        if parsed.exchange_date != request.selected_date {
            *rejection_counts
                .entry(RejectionReason::WrongDate)
                .or_default() += 1;
            continue;
        }
        let slot = match map_slot(&parsed, &request.session) {
            Ok(value) => value,
            Err(reason) => {
                *rejection_counts.entry(reason).or_default() += 1;
                continue;
            }
        };
        match bar.close.parse::<f64>() {
            Ok(value) if value.is_finite() => {}
            Ok(_) => {
                *rejection_counts
                    .entry(RejectionReason::NonFiniteClose)
                    .or_default() += 1;
                continue;
            }
            Err(_) => {
                *rejection_counts
                    .entry(RejectionReason::InvalidClose)
                    .or_default() += 1;
                continue;
            }
        }
        let open = match bar.open.parse::<f64>() {
            Ok(value) if value.is_finite() => value,
            _ => {
                *rejection_counts
                    .entry(RejectionReason::InvalidClose)
                    .or_default() += 1;
                continue;
            }
        };
        let high = match bar.high.parse::<f64>() {
            Ok(value) if value.is_finite() => value,
            _ => {
                *rejection_counts
                    .entry(RejectionReason::InvalidClose)
                    .or_default() += 1;
                continue;
            }
        };
        let low = match bar.low.parse::<f64>() {
            Ok(value) if value.is_finite() => value,
            _ => {
                *rejection_counts
                    .entry(RejectionReason::InvalidClose)
                    .or_default() += 1;
                continue;
            }
        };
        let close = bar.close.parse::<f64>().expect("validated close");
        let session_id = SessionId::new(moo_domain::MarketDate::new(
            request.selected_date.year(),
            request.selected_date.month() as u8,
            request.selected_date.day() as u8,
        ));
        let canonical_bar = CanonicalOhlcvBar {
            symbol: request.symbol.clone(),
            minute_ts: UtcMillis::from_unix_millis(
                slot.timestamp.with_timezone(&Utc).timestamp_millis(),
            ),
            session_id: format!(
                "{:04}-{:02}-{:02}",
                session_id.market_date.year,
                session_id.market_date.month,
                session_id.market_date.day
            ),
            open,
            high,
            low,
            close,
            volume: bar.volume as u64,
        };
        let point = TimelineNormalizedPoint {
            slot: slot.index,
            timestamp: slot.timestamp,
            bar: canonical_bar,
            timeline_point: TimelinePointView {
                time: bar.time.clone(),
                price: bar.close.clone(),
                volume: Some(bar.volume),
                avg_price: None,
                previous_close: None,
            },
        };
        if by_slot.insert(slot.index, point).is_some() {
            duplicate_count += 1;
            *rejection_counts
                .entry(RejectionReason::DuplicateSuperseded)
                .or_default() += 1;
        }
    }
    if by_slot.is_empty() {
        return Err(TimelineNormalizationError::NoValidBars);
    }
    let points: Vec<_> = by_slot.into_values().collect();
    let bars = points.iter().map(|point| point.bar.clone()).collect();
    let first_timestamp = points.first().map(|p| p.timeline_point.time.clone());
    let last_timestamp = points.last().map(|p| p.timeline_point.time.clone());
    let present_slot_count = points.len();
    let missing_slot_count = request.session.expected_slots - present_slot_count;
    Ok(TimelineNormalizationResult {
        symbol: request.symbol.clone(),
        selected_date: request.selected_date,
        session: request.session.clone(),
        bars,
        points,
        evidence: TimelineNormalizationEvidence {
            input_count: request.bars.len(),
            parsed_count,
            accepted_count: present_slot_count,
            rejected_count: request.bars.len() - present_slot_count - duplicate_count,
            duplicate_count,
            expected_slot_count: request.session.expected_slots,
            present_slot_count,
            missing_slot_count,
            first_timestamp,
            last_timestamp,
            rejection_counts,
        },
    })
}

pub struct TimelineNormalizationRequest<'a> {
    pub symbol: &'a Security,
    pub selected_date: NaiveDate,
    pub session: TimelineSessionSpec,
    pub bars: &'a [CandleView],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;
    struct Clock(DateTime<Utc>);
    impl TimelineClock for Clock {
        fn now_utc(&self) -> DateTime<Utc> {
            self.0
        }
    }
    fn date(value: &str) -> NaiveDate {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap()
    }
    fn bar(time: &str, close: &str) -> CandleView {
        CandleView {
            is_blank: false,
            time: time.into(),
            open: close.into(),
            high: close.into(),
            low: close.into(),
            close: close.into(),
            volume: 0,
            turnover: None,
        }
    }
    #[test]
    fn latest_uses_new_york_and_ten_calendar_dates() {
        let c = Clock(Utc.with_ymd_and_hms(2026, 7, 29, 2, 0, 0).unwrap());
        let seq = date_candidates(TimelineDateSelection::Latest, &c);
        // 2026-07-28 is a Tuesday; the 10-calendar-day lookback contains 7
        // weekdays, emitted newest-first (weekends excluded since 000P.5).
        assert_eq!(seq.candidates[0], date("2026-07-28"));
        assert_eq!(seq.candidates.len(), 7);
        assert_eq!(seq.candidates[6], date("2026-07-20"));
        for candidate in &seq.candidates {
            assert!(candidate.weekday().num_days_from_monday() < 5);
        }
    }
    #[test]
    fn explicit_is_one_date() {
        let seq = date_candidates(
            TimelineDateSelection::Explicit(date("2026-07-28")),
            &Clock(Utc::now()),
        );
        assert_eq!(seq.candidates, vec![date("2026-07-28")]);
    }
    #[test]
    fn slots_boundaries() {
        let s = TimelineSessionSpec::us_rth();
        assert_eq!(
            map_slot(&parse_timestamp("2026-07-28 09:30:00").unwrap(), &s)
                .unwrap()
                .index,
            0
        );
        assert_eq!(
            map_slot(&parse_timestamp("2026-07-28 15:59:00").unwrap(), &s)
                .unwrap()
                .index,
            389
        );
        assert_eq!(
            map_slot(&parse_timestamp("2026-07-28 16:00:00").unwrap(), &s),
            Err(RejectionReason::OutsideSession)
        );
    }
    #[test]
    fn normalizer_sorts_deduplicates_and_counts_missing() {
        let symbol = Security::new(Market::Us, "AAPL");
        let bars = vec![
            bar("2026-07-28 15:59:00", "103"),
            bar("2026-07-28 09:30:00", "100"),
            bar("2026-07-28 09:30:00", "101"),
            bar("2026-07-28 16:00:00", "104"),
        ];
        let result = normalize_timeline_bars(&TimelineNormalizationRequest {
            symbol: &symbol,
            selected_date: date("2026-07-28"),
            session: TimelineSessionSpec::us_rth(),
            bars: &bars,
        })
        .unwrap();
        assert_eq!(result.points[0].slot, 0);
        assert_eq!(result.points[0].timeline_point.price, "101");
        assert_eq!(result.points.last().unwrap().slot, 389);
        assert_eq!(result.evidence.duplicate_count, 1);
        assert_eq!(result.evidence.missing_slot_count, 388);
    }

    #[test]
    fn preserves_valid_price_text_exactly() {
        let symbol = Security::new(Market::Us, "AAPL");
        for value in ["100", "100.0", "100.500000", "0.01", "100.123456", "-2.5"] {
            let result = normalize_timeline_bars(&TimelineNormalizationRequest {
                symbol: &symbol,
                selected_date: date("2026-07-28"),
                session: TimelineSessionSpec::us_rth(),
                bars: &[bar("2026-07-28 09:30:00", value)],
            })
            .unwrap();
            assert_eq!(result.points[0].timeline_point.price, value);
        }
    }

    #[test]
    fn rejects_invalid_and_non_finite_price_text() {
        let symbol = Security::new(Market::Us, "AAPL");
        for value in ["invalid", "NaN", "inf", "-inf"] {
            let result = normalize_timeline_bars(&TimelineNormalizationRequest {
                symbol: &symbol,
                selected_date: date("2026-07-28"),
                session: TimelineSessionSpec::us_rth(),
                bars: &[bar("2026-07-28 09:30:00", value)],
            });
            assert_eq!(result, Err(TimelineNormalizationError::NoValidBars));
        }
    }

    #[test]
    fn latest_candidates_skip_weekends_to_avoid_guaranteed_miss_rpcs() {
        // 2024-03-10 is a Sunday; the first emitted candidate must be the last
        // trading day (Friday 2024-03-08), never the weekend.
        let c = Clock(Utc.with_ymd_and_hms(2024, 3, 10, 5, 0, 0).unwrap());
        let seq = date_candidates(TimelineDateSelection::Latest, &c);
        assert_eq!(seq.candidates[0], date("2024-03-08"));
        for candidate in &seq.candidates {
            assert!(candidate.weekday().num_days_from_monday() < 5);
        }
    }

    #[test]
    fn half_day_session_has_210_slots_and_maps_last_minute() {
        let date = date("2026-11-27");
        let session = TimelineSessionSpec::for_date(date);
        assert_eq!(session.expected_slots, US_HALF_DAY_EXPECTED_SLOTS);
        assert_eq!(session.close, NaiveTime::from_hms_opt(13, 0, 0).unwrap());
        let parsed = parse_timestamp("2026-11-27 12:59:00").unwrap();
        assert_eq!(map_slot(&parsed, &session).unwrap().index, 209);
    }

    #[test]
    fn full_session_has_no_missing_slots() {
        let symbol = Security::new(Market::Us, "AAPL");
        let bars = (0..RTH_EXPECTED_SLOTS)
            .map(|slot| {
                let total = 9 * 60 + 30 + slot;
                let hour = total / 60;
                let minute = total % 60;
                bar(&format!("2026-07-28 {hour:02}:{minute:02}:00"), "100")
            })
            .collect::<Vec<_>>();
        let result = normalize_timeline_bars(&TimelineNormalizationRequest {
            symbol: &symbol,
            selected_date: date("2026-07-28"),
            session: TimelineSessionSpec::us_rth(),
            bars: &bars,
        })
        .unwrap();
        assert_eq!(result.points.len(), RTH_EXPECTED_SLOTS);
        assert_eq!(result.evidence.missing_slot_count, 0);
        assert_eq!(
            result.evidence.present_slot_count + result.evidence.missing_slot_count,
            390
        );
    }
}
