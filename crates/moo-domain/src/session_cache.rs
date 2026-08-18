use std::collections::HashMap;

use crate::{
    calculate_rs1m, DomainError, OneMinuteBar, RS1mSample, RS1mSampleStatus, Symbol, UtcMillis,
};

pub const REGULAR_SESSION_MINUTES: usize = 390;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct MarketDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl MarketDate {
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }
    fn days(self) -> i64 {
        days_from_civil(self.year, self.month as i32, self.day as i32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SessionId {
    pub market_date: MarketDate,
}

impl SessionId {
    pub const fn new(market_date: MarketDate) -> Self {
        Self { market_date }
    }
    pub fn timestamp_for_index(self, index: MinuteIndex) -> UtcMillis {
        let dst = is_us_dst(self.market_date);
        let offset = if dst { -4 } else { -5 };
        let local_seconds =
            self.market_date.days() * 86_400 + (9 * 60 + 30 + index.value() as i64) * 60;
        UtcMillis::from_unix_millis((local_seconds - offset * 3_600) * 1_000)
    }
    fn expected_label(self) -> String {
        format!(
            "{:04}-{:02}-{:02}",
            self.market_date.year, self.market_date.month, self.market_date.day
        )
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct MinuteIndex(u16);

impl MinuteIndex {
    pub const fn try_new(value: u16) -> Result<Self, DomainError> {
        if value < REGULAR_SESSION_MINUTES as u16 {
            Ok(Self(value))
        } else {
            Err(DomainError::InvalidMinuteIndex { value })
        }
    }
    pub fn from_session_timestamp(
        session: SessionId,
        timestamp: UtcMillis,
    ) -> Result<Self, DomainError> {
        let millis = timestamp.as_unix_millis();
        if millis.rem_euclid(60_000) != 0 {
            return Err(DomainError::OutsideRegularSession { timestamp });
        }
        let utc_seconds = millis.div_euclid(1_000);
        for offset in [-5_i64, -4_i64] {
            let local_seconds = utc_seconds + offset * 3_600;
            let (days, seconds) = (
                local_seconds.div_euclid(86_400),
                local_seconds.rem_euclid(86_400),
            );
            let (year, month, day) = civil_from_days(days);
            if year != session.market_date.year
                || month != session.market_date.month as i32
                || day != session.market_date.day as i32
            {
                continue;
            }
            if offset == -4 && !is_us_dst(session.market_date)
                || offset == -5 && is_us_dst(session.market_date)
            {
                continue;
            }
            let minute = seconds / 60;
            if (9 * 60 + 30..=15 * 60 + 59).contains(&minute) {
                return Ok(Self((minute - 570) as u16));
            }
        }
        Err(DomainError::OutsideRegularSession { timestamp })
    }
    pub const fn value(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted,
    Replaced,
    Unchanged,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DaySeries<T> {
    slots: Vec<Option<T>>,
    present: usize,
}

impl<T> Default for DaySeries<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T> DaySeries<T> {
    pub fn new() -> Self {
        Self {
            slots: (0..REGULAR_SESSION_MINUTES).map(|_| None).collect(),
            present: 0,
        }
    }
    pub const fn capacity_minutes(&self) -> usize {
        REGULAR_SESSION_MINUTES
    }
    pub fn len_present(&self) -> usize {
        self.present
    }
    pub fn get(&self, index: MinuteIndex) -> Option<&T> {
        self.slots[index.as_usize()].as_ref()
    }
    pub fn contains(&self, index: MinuteIndex) -> bool {
        self.get(index).is_some()
    }
    pub fn insert(&mut self, index: MinuteIndex, value: T) -> InsertOutcome
    where
        T: PartialEq,
    {
        let slot = &mut self.slots[index.as_usize()];
        match slot {
            None => {
                *slot = Some(value);
                self.present += 1;
                InsertOutcome::Inserted
            }
            Some(old) if *old == value => InsertOutcome::Unchanged,
            Some(old) => {
                *old = value;
                InsertOutcome::Replaced
            }
        }
    }
    pub fn iter_slots(&self) -> impl Iterator<Item = (MinuteIndex, Option<&T>)> {
        self.slots
            .iter()
            .enumerate()
            .map(|(i, v)| (MinuteIndex(i as u16), v.as_ref()))
    }
    pub fn iter_present(&self) -> impl Iterator<Item = (MinuteIndex, &T)> {
        self.iter_slots().filter_map(|(i, v)| v.map(|v| (i, v)))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BarStore {
    series_by_symbol: HashMap<Symbol, DaySeries<OneMinuteBar>>,
}
impl BarStore {
    pub fn insert(
        &mut self,
        session: SessionId,
        bar: OneMinuteBar,
    ) -> Result<InsertOutcome, DomainError> {
        if bar.session_id != session.expected_label() {
            return Err(DomainError::BarSessionMismatch);
        }
        let index = MinuteIndex::from_session_timestamp(session, bar.minute_ts)?;
        let series = self.series_by_symbol.entry(bar.symbol.clone()).or_default();
        Ok(series.insert(index, bar))
    }
    pub fn get(&self, symbol: &Symbol, index: MinuteIndex) -> Option<&OneMinuteBar> {
        self.series_by_symbol.get(symbol)?.get(index)
    }
    pub fn series(&self, symbol: &Symbol) -> Option<&DaySeries<OneMinuteBar>> {
        self.series_by_symbol.get(symbol)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AlignmentResult<'a> {
    Ready {
        tracked: &'a OneMinuteBar,
        benchmark: &'a OneMinuteBar,
    },
    MissingTracked,
    MissingBenchmark,
    MissingBoth,
}

pub struct MinuteAligner;
impl MinuteAligner {
    pub fn align<'a>(
        store: &'a BarStore,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute: MinuteIndex,
    ) -> AlignmentResult<'a> {
        match (store.get(tracked, minute), store.get(benchmark, minute)) {
            (Some(tracked), Some(benchmark)) => AlignmentResult::Ready { tracked, benchmark },
            (Some(_), None) => AlignmentResult::MissingBenchmark,
            (None, Some(_)) => AlignmentResult::MissingTracked,
            (None, None) => AlignmentResult::MissingBoth,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RsStore {
    series_by_symbol: HashMap<Symbol, DaySeries<RS1mSample>>,
}
impl RsStore {
    fn insert(&mut self, symbol: Symbol, index: MinuteIndex, sample: RS1mSample) -> InsertOutcome {
        self.series_by_symbol
            .entry(symbol)
            .or_default()
            .insert(index, sample)
    }
    pub fn get(&self, symbol: &Symbol, index: MinuteIndex) -> Option<&RS1mSample> {
        self.series_by_symbol.get(symbol)?.get(index)
    }
    pub fn series(&self, symbol: &Symbol) -> Option<&DaySeries<RS1mSample>> {
        self.series_by_symbol.get(symbol)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionCache {
    session_id: SessionId,
    bars: BarStore,
    rs: RsStore,
}
impl SessionCache {
    pub fn new(session_id: SessionId) -> Self {
        Self {
            session_id,
            bars: BarStore::default(),
            rs: RsStore::default(),
        }
    }
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }
    pub fn insert_bar(&mut self, bar: OneMinuteBar) -> Result<InsertOutcome, DomainError> {
        self.bars.insert(self.session_id, bar)
    }
    pub fn bar(&self, symbol: &Symbol, minute: MinuteIndex) -> Option<&OneMinuteBar> {
        self.bars.get(symbol, minute)
    }
    pub fn calculate_minute(
        &mut self,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute: MinuteIndex,
    ) -> Result<RS1mSample, DomainError> {
        let sample = match MinuteAligner::align(&self.bars, tracked, benchmark, minute) {
            AlignmentResult::Ready { tracked, benchmark } => calculate_rs1m(tracked, benchmark)?,
            AlignmentResult::MissingTracked => missing_sample(
                self.session_id,
                tracked.clone(),
                benchmark.clone(),
                minute,
                RS1mSampleStatus::MissingTrackedBar,
            ),
            AlignmentResult::MissingBenchmark => missing_sample(
                self.session_id,
                tracked.clone(),
                benchmark.clone(),
                minute,
                RS1mSampleStatus::MissingBenchmarkBar,
            ),
            AlignmentResult::MissingBoth => missing_sample(
                self.session_id,
                tracked.clone(),
                benchmark.clone(),
                minute,
                RS1mSampleStatus::MissingBothBars,
            ),
        };
        self.rs.insert(tracked.clone(), minute, sample.clone());
        Ok(sample)
    }
    pub fn sample(&self, tracked: &Symbol, minute: MinuteIndex) -> Option<&RS1mSample> {
        self.rs.get(tracked, minute)
    }
    pub fn rs_series(&self, tracked: &Symbol) -> Option<&DaySeries<RS1mSample>> {
        self.rs.series(tracked)
    }
    pub fn recalculate_series(
        &mut self,
        tracked: &Symbol,
        benchmark: &Symbol,
    ) -> Result<(), DomainError> {
        for raw in 0..REGULAR_SESSION_MINUTES as u16 {
            self.calculate_minute(tracked, benchmark, MinuteIndex::try_new(raw)?)?;
        }
        Ok(())
    }
}

fn missing_sample(
    session: SessionId,
    tracked: Symbol,
    benchmark: Symbol,
    minute: MinuteIndex,
    status: RS1mSampleStatus,
) -> RS1mSample {
    RS1mSample {
        symbol: tracked,
        benchmark,
        minute_ts: session.timestamp_for_index(minute),
        value: None,
        symbol_return: None,
        benchmark_return: None,
        status,
        quality: Default::default(),
    }
}

fn is_us_dst(date: MarketDate) -> bool {
    let march_sunday = nth_sunday(date.year, 3, 2);
    let november_sunday = nth_sunday(date.year, 11, 1);
    (date.month > 3 && date.month < 11)
        || (date.month == 3 && date.day >= march_sunday)
        || (date.month == 11 && date.day < november_sunday)
}
fn nth_sunday(year: i32, month: i32, nth: i32) -> u8 {
    let first = days_from_civil(year, month, 1);
    (1 + ((7 - (first + 4).rem_euclid(7)) % 7) + 7_i64 * (nth as i64 - 1)) as u8
}
fn days_from_civil(y: i32, m: i32, d: i32) -> i64 {
    let y = y - (m <= 2) as i32;
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era as i64 * 146097 + doe as i64 - 719468
}
fn civil_from_days(z: i64) -> (i32, i32, i32) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y as i32 + (m <= 2) as i32, m as i32, d as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn date(y: i32, m: u8, d: u8) -> SessionId {
        SessionId::new(MarketDate::new(y, m, d))
    }
    fn bar(session: SessionId, symbol: &str, index: MinuteIndex, close: f64) -> OneMinuteBar {
        OneMinuteBar::try_new(
            Symbol::parse(symbol).unwrap(),
            session.timestamp_for_index(index),
            format!(
                "{:04}-{:02}-{:02}",
                session.market_date.year, session.market_date.month, session.market_date.day
            ),
            100.0,
            100.0_f64.max(close),
            100.0_f64.min(close),
            close,
            1,
        )
        .unwrap()
    }
    #[test]
    fn minute_mapping_winter_and_summer() {
        let winter = date(2024, 1, 2);
        let summer = date(2024, 7, 1);
        assert_eq!(
            MinuteIndex::from_session_timestamp(
                winter,
                winter.timestamp_for_index(MinuteIndex::try_new(0).unwrap())
            )
            .unwrap()
            .value(),
            0
        );
        assert_eq!(
            MinuteIndex::from_session_timestamp(
                summer,
                summer.timestamp_for_index(MinuteIndex::try_new(389).unwrap())
            )
            .unwrap()
            .value(),
            389
        );
        assert_eq!(
            winter
                .timestamp_for_index(MinuteIndex::try_new(0).unwrap())
                .as_unix_millis(),
            1704205800000
        );
        assert_eq!(
            summer
                .timestamp_for_index(MinuteIndex::try_new(0).unwrap())
                .as_unix_millis(),
            1719840600000
        );
    }
    #[test]
    fn minute_bounds_are_strict() {
        assert!(MinuteIndex::try_new(390).is_err());
        let s = date(2024, 1, 2);
        assert!(MinuteIndex::from_session_timestamp(
            s,
            UtcMillis::from_unix_millis(
                s.timestamp_for_index(MinuteIndex::try_new(0).unwrap())
                    .as_unix_millis()
                    - 60_000
            )
        )
        .is_err());
        assert!(MinuteIndex::from_session_timestamp(
            s,
            UtcMillis::from_unix_millis(
                s.timestamp_for_index(MinuteIndex::try_new(389).unwrap())
                    .as_unix_millis()
                    + 60_000
            )
        )
        .is_err());
    }
    #[test]
    fn day_series_replaces_and_iterates_by_minute() {
        let mut series = DaySeries::new();
        let a = MinuteIndex::try_new(2).unwrap();
        let b = MinuteIndex::try_new(1).unwrap();
        assert_eq!(series.capacity_minutes(), 390);
        assert_eq!(series.insert(a, 1), InsertOutcome::Inserted);
        assert_eq!(series.insert(b, 2), InsertOutcome::Inserted);
        assert_eq!(series.insert(a, 3), InsertOutcome::Replaced);
        assert_eq!(series.get(a), Some(&3));
        assert_eq!(
            series
                .iter_present()
                .map(|(i, _)| i.value())
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
    }
    #[test]
    fn cache_alignment_missing_and_valid() {
        let s = date(2024, 1, 2);
        let mut c = SessionCache::new(s);
        let i = MinuteIndex::try_new(0).unwrap();
        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();
        c.insert_bar(bar(s, "AAPL", i, 101.0)).unwrap();
        assert_eq!(
            c.calculate_minute(&tracked, &benchmark, i).unwrap().status,
            RS1mSampleStatus::MissingBenchmarkBar
        );
        c.insert_bar(bar(s, "QQQ", i, 101.0)).unwrap();
        let sample = c.calculate_minute(&tracked, &benchmark, i).unwrap();
        assert_eq!(sample.status, RS1mSampleStatus::Valid);
        assert!(sample.value.unwrap().as_decimal().is_finite());
    }
    #[test]
    fn cross_session_and_order_replay_are_deterministic() {
        let a = date(2024, 1, 2);
        let b = date(2024, 1, 3);
        let i = MinuteIndex::try_new(0).unwrap();
        let mut c = SessionCache::new(a);
        assert_eq!(
            c.insert_bar(bar(b, "AAPL", i, 101.0)),
            Err(DomainError::BarSessionMismatch)
        );
        let mut x = SessionCache::new(a);
        let mut y = SessionCache::new(a);
        let bars = [bar(a, "AAPL", i, 101.0), bar(a, "QQQ", i, 101.0)];
        x.insert_bar(bars[0].clone()).unwrap();
        x.insert_bar(bars[1].clone()).unwrap();
        y.insert_bar(bars[1].clone()).unwrap();
        y.insert_bar(bars[0].clone()).unwrap();
        let s = Symbol::parse("AAPL").unwrap();
        let q = Symbol::parse("QQQ").unwrap();
        assert_eq!(x.calculate_minute(&s, &q, i), y.calculate_minute(&s, &q, i));
    }
}
