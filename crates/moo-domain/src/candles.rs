//! Canonical regular-session candles and deterministic interval aggregation.
//!
//! Product intervals are deliberately independent of Moomoo's native KL enum.
//! A supported interval must partition the standard 390-minute US regular
//! session exactly, so `1 <= N <= 30 && 390 % N == 0`.

use std::collections::BTreeMap;

use crate::{DomainError, MinuteIndex, SessionId, Symbol};

const SUPPORTED_INTERVALS: [u16; 10] = [1, 2, 3, 5, 6, 10, 13, 15, 26, 30];

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct CandleIntervalMinutes(u16);

impl CandleIntervalMinutes {
    pub const DEFAULT: Self = Self(3);

    pub fn try_from_minutes(value: u16) -> Result<Self, DomainError> {
        if SUPPORTED_INTERVALS.contains(&value) {
            Ok(Self(value))
        } else {
            Err(DomainError::InvalidCandleInterval { value })
        }
    }

    pub const fn minutes(self) -> u16 {
        self.0
    }

    pub const fn buckets_per_regular_session(self) -> usize {
        390 / self.0 as usize
    }
}

impl TryFrom<u16> for CandleIntervalMinutes {
    type Error = DomainError;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        Self::try_from_minutes(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CandleCompleteness {
    Complete,
    Partial,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalCandle {
    pub symbol: Symbol,
    pub session: SessionId,
    pub minute: MinuteIndex,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
    pub turnover: Option<f64>,
}

impl CanonicalCandle {
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        symbol: Symbol,
        session: SessionId,
        minute: MinuteIndex,
        open: f64,
        high: f64,
        low: f64,
        close: f64,
        volume: u64,
        turnover: Option<f64>,
    ) -> Result<Self, DomainError> {
        let values = [open, high, low];
        if values
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
            || !close.is_finite()
            || close <= 0.0
            || high < open
            || high < low
            || high < close
            || low > open
            || low > close
        {
            return Err(DomainError::InvalidCandle {
                reason: "OHLC must be finite, positive, and internally consistent",
            });
        }
        if turnover.is_some_and(|value| !value.is_finite() || value < 0.0) {
            return Err(DomainError::InvalidCandle {
                reason: "turnover must be finite and nonnegative",
            });
        }
        Ok(Self {
            symbol,
            session,
            minute,
            open,
            high,
            low,
            close,
            volume,
            turnover,
        })
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AggregatedCandle {
    pub symbol: Symbol,
    pub session: SessionId,
    pub interval: CandleIntervalMinutes,
    pub bucket: u16,
    pub start_minute: MinuteIndex,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
    pub turnover: Option<f64>,
    pub completeness: CandleCompleteness,
}

/// Aggregate a deduplicated (or deduplicated-by-this-function) regular-session
/// series. Input may be unsorted. Candles from other sessions or symbols are
/// rejected; duplicate minute identities are rejected rather than double-counted.
/// Missing minutes remain observable through `Partial` completeness: no
/// synthetic OHLCV rows are inserted.
pub fn aggregate_session(
    candles: &[CanonicalCandle],
    interval: CandleIntervalMinutes,
) -> Result<Vec<AggregatedCandle>, DomainError> {
    if candles.is_empty() {
        return Ok(Vec::new());
    }
    let symbol = candles[0].symbol.clone();
    let session = candles[0].session;
    let mut by_minute = BTreeMap::new();
    for candle in candles {
        if candle.symbol != symbol {
            return Err(DomainError::InvalidCandle {
                reason: "mixed symbols in one session aggregation",
            });
        }
        if candle.session != session {
            return Err(DomainError::CandleSessionMismatch);
        }
        if by_minute.insert(candle.minute.value(), candle).is_some() {
            return Err(DomainError::DuplicateCandleMinute {
                minute: candle.minute.value(),
            });
        }
    }

    let mut buckets: BTreeMap<u16, Vec<&CanonicalCandle>> = BTreeMap::new();
    let n = interval.minutes();
    for candle in by_minute.values() {
        buckets
            .entry(candle.minute.value() / n)
            .or_default()
            .push(candle);
    }

    buckets
        .into_iter()
        .map(|(bucket, members)| {
            let first = members[0];
            let last = members[members.len() - 1];
            let expected_start = bucket * n;
            let expected_end = expected_start + n - 1;
            let present = members.len() as u16;
            let volume = members.iter().try_fold(0_u64, |sum, candle| {
                sum.checked_add(candle.volume)
                    .ok_or(DomainError::InvalidCandle {
                        reason: "volume sum overflow",
                    })
            })?;
            let turnover = if members.iter().all(|candle| candle.turnover.is_some()) {
                Some(members.iter().map(|candle| candle.turnover.unwrap()).sum())
            } else {
                None
            };
            Ok(AggregatedCandle {
                symbol: symbol.clone(),
                session,
                interval,
                bucket,
                start_minute: MinuteIndex::try_new(expected_start)?,
                open: first.open,
                high: members
                    .iter()
                    .map(|candle| candle.high)
                    .fold(f64::MIN, f64::max),
                low: members
                    .iter()
                    .map(|candle| candle.low)
                    .fold(f64::MAX, f64::min),
                close: last.close,
                volume,
                turnover,
                completeness: if present == n
                    && members.iter().enumerate().all(|(offset, candle)| {
                        candle.minute.value() == expected_start + offset as u16
                    })
                    && last.minute.value() == expected_end
                {
                    CandleCompleteness::Complete
                } else {
                    CandleCompleteness::Partial
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MarketDate, MinuteIndex};

    fn session() -> SessionId {
        SessionId::new(MarketDate::new(2024, 1, 2))
    }

    fn candle(minute: u16, base: f64) -> CanonicalCandle {
        CanonicalCandle::try_new(
            Symbol::parse_qualified("US.TEST").unwrap(),
            session(),
            MinuteIndex::try_new(minute).unwrap(),
            base,
            base + 2.0,
            base - 1.0,
            base + 1.0,
            u64::from(minute + 1),
            Some(f64::from(minute)),
        )
        .unwrap()
    }

    #[test]
    fn validates_supported_intervals_and_bucket_counts() {
        let expected = [
            (1, 390),
            (2, 195),
            (3, 130),
            (5, 78),
            (6, 65),
            (10, 39),
            (13, 30),
            (15, 26),
            (26, 15),
            (30, 13),
        ];
        for (minutes, buckets) in expected {
            let interval = CandleIntervalMinutes::try_from_minutes(minutes).unwrap();
            assert_eq!(interval.buckets_per_regular_session(), buckets);
        }
        for minutes in [0, 4, 7, 11, 12, 20, 25, 29, 31] {
            assert!(
                CandleIntervalMinutes::try_from_minutes(minutes).is_err(),
                "{minutes}"
            );
        }
    }

    #[test]
    fn aggregates_three_minutes_ohlcv_and_turnover() {
        let mut a = candle(0, 100.0);
        a.high = 103.0;
        a.low = 99.0;
        a.close = 102.0;
        a.volume = 10;
        a.turnover = Some(1.0);
        let mut b = candle(1, 102.0);
        b.high = 105.0;
        b.low = 101.0;
        b.close = 104.0;
        b.volume = 20;
        b.turnover = Some(2.0);
        let mut c = candle(2, 104.0);
        c.high = 106.0;
        c.low = 100.0;
        c.close = 101.0;
        c.volume = 30;
        c.turnover = Some(3.0);
        let out = aggregate_session(
            &[c, a, b],
            CandleIntervalMinutes::try_from_minutes(3).unwrap(),
        )
        .unwrap();
        assert_eq!(out.len(), 1);
        let out = &out[0];
        assert_eq!(
            (
                out.open,
                out.high,
                out.low,
                out.close,
                out.volume,
                out.turnover
            ),
            (100.0, 106.0, 99.0, 101.0, 60, Some(6.0))
        );
        assert_eq!(out.completeness, CandleCompleteness::Complete);
    }

    #[test]
    fn supports_non_native_thirteen_and_twenty_six_minute_partitions() {
        let all: Vec<_> = (0..390)
            .map(|minute| candle(minute, 100.0 + f64::from(minute)))
            .collect();
        let thirteen =
            aggregate_session(&all, CandleIntervalMinutes::try_from_minutes(13).unwrap()).unwrap();
        assert_eq!(thirteen.len(), 30);
        assert_eq!(thirteen[0].start_minute.value(), 0);
        assert_eq!(thirteen[29].start_minute.value(), 377);
        let twenty_six =
            aggregate_session(&all, CandleIntervalMinutes::try_from_minutes(26).unwrap()).unwrap();
        assert_eq!(twenty_six.len(), 15);
        assert_eq!(twenty_six[14].start_minute.value(), 364);
        assert_eq!(
            twenty_six
                .iter()
                .filter(|c| c.completeness == CandleCompleteness::Complete)
                .count(),
            15
        );
    }

    #[test]
    fn one_minute_passthrough_and_partial_gap_are_explicit() {
        let input = vec![candle(0, 100.0), candle(2, 102.0)];
        let out =
            aggregate_session(&input, CandleIntervalMinutes::try_from_minutes(1).unwrap()).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].open, input[0].open);
        assert_eq!(out[1].completeness, CandleCompleteness::Complete);
        let out =
            aggregate_session(&input, CandleIntervalMinutes::try_from_minutes(3).unwrap()).unwrap();
        assert_eq!(out[0].completeness, CandleCompleteness::Partial);
    }

    #[test]
    fn rejects_mixed_sessions_and_duplicates() {
        let input = [candle(0, 100.0), candle(0, 101.0)];
        assert!(matches!(
            aggregate_session(&input, CandleIntervalMinutes::DEFAULT),
            Err(DomainError::DuplicateCandleMinute { .. })
        ));
        let mut other = candle(1, 101.0);
        other.session = SessionId::new(MarketDate::new(2024, 1, 3));
        assert!(matches!(
            aggregate_session(&[candle(0, 100.0), other], CandleIntervalMinutes::DEFAULT),
            Err(DomainError::CandleSessionMismatch)
        ));
    }

    #[test]
    fn full_session_has_no_gaps_for_every_supported_interval() {
        let all: Vec<_> = (0..390).map(|minute| candle(minute, 100.0)).collect();
        for minutes in [1, 2, 3, 5, 6, 10, 13, 15, 26, 30] {
            let out = aggregate_session(
                &all,
                CandleIntervalMinutes::try_from_minutes(minutes).unwrap(),
            )
            .unwrap();
            assert_eq!(out.len(), 390 / usize::from(minutes));
            assert!(out
                .iter()
                .all(|candle| candle.completeness == CandleCompleteness::Complete));
        }
    }
}
