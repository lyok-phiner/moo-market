//! Normalized native K-line cache for chart candles and RS data.
//!
//! Stores per-security, per-interval normalized `KlineCandle` entries
//! from GetKL history and UpdateKL pushes. Bounded to 1000 entries per
//! security/interval key.

use std::collections::{BTreeMap, HashMap, VecDeque};

use chrono::{Datelike, TimeZone};
use moo::api::{CandleView, GetCandlesResult, KlinePeriod, Security};
use moo_domain::{
    CandleDataStatus, CanonicalCandle, CanonicalCandleSnapshot, MarketDate, SessionId,
};

fn candle_verify_enabled() -> bool {
    std::env::var("MOO_VERIFY_CANDLES")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

/// A normalized K-line candle from OpenD data, before conversion to the TUI
/// relative-strength domain model.
#[derive(Debug, Clone, PartialEq)]
pub struct KlineCandle {
    pub security: Security,
    pub interval: KlinePeriod,
    pub time_key: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: Option<u64>,
    pub turnover: Option<f64>,
    pub is_blank: bool,
    /// The raw update_time from the GetKL response or UpdateKL push, if available.
    pub update_time: Option<String>,
}

/// Maximum entries per `(Security, KlinePeriod)` cache key.
pub const MAX_CACHE_ENTRIES: usize = 1000;

pub fn normalize_candle(
    security: &Security,
    interval: KlinePeriod,
    candle: &CandleView,
    update_time: Option<String>,
) -> Option<KlineCandle> {
    let open = candle.open.parse::<f64>().ok()?;
    let high = candle.high.parse::<f64>().ok()?;
    let low = candle.low.parse::<f64>().ok()?;
    let close = candle.close.parse::<f64>().ok()?;
    if ![open, high, low, close]
        .iter()
        .all(|value| value.is_finite())
    {
        return None;
    }
    Some(KlineCandle {
        security: security.clone(),
        interval,
        time_key: candle.time.clone(),
        open,
        high,
        low,
        close,
        volume: u64::try_from(candle.volume).ok(),
        turnover: candle
            .turnover
            .as_deref()
            .and_then(|value| value.parse().ok()),
        is_blank: false,
        update_time,
    })
}

/// Bounded in-memory K-line candle cache, keyed by `(Security, KlinePeriod)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonicalCandleSource {
    Historical,
    Realtime,
}

#[derive(Debug, Clone)]
struct CanonicalEntry {
    candle: CanonicalCandle,
    source: CanonicalCandleSource,
}

pub struct KlineCache {
    series: HashMap<(Security, KlinePeriod), VecDeque<KlineCandle>>,
    canonical: HashMap<(String, KlinePeriod, SessionId), BTreeMap<u16, CanonicalEntry>>,
}

impl KlineCache {
    pub fn new() -> Self {
        Self {
            series: HashMap::new(),
            canonical: HashMap::new(),
        }
    }
}

impl Default for KlineCache {
    fn default() -> Self {
        Self::new()
    }
}

impl KlineCache {
    /// Insert or update a candle.
    /// Returns the number of entries after insertion.
    pub fn upsert(&mut self, security: Security, interval: KlinePeriod, candle: KlineCandle) {
        let key = (security, interval);
        let list = self.series.entry(key).or_default();
        if let Some(existing) = list.iter_mut().find(|c| c.time_key == candle.time_key) {
            *existing = candle;
        } else {
            list.push_back(candle);
        }
        while list.len() > MAX_CACHE_ENTRIES {
            list.pop_front();
        }
    }

    /// Seed the cache with a batch of candles. Preserves chronological order.
    /// Duplicate time_keys keep the latest entry.
    pub fn seed(&mut self, security: Security, interval: KlinePeriod, candles: Vec<KlineCandle>) {
        let key = (security, interval);
        let list = self.series.entry(key).or_default();
        for candle in candles {
            if let Some(existing) = list.iter_mut().find(|c| c.time_key == candle.time_key) {
                *existing = candle;
            } else {
                list.push_back(candle);
            }
        }
        while list.len() > MAX_CACHE_ENTRIES {
            list.pop_front();
        }
    }

    /// Get all cached candles for a security/interval pair, oldest first.
    pub fn get(
        &self,
        security: &Security,
        interval: KlinePeriod,
    ) -> Option<&VecDeque<KlineCandle>> {
        self.series.get(&(security.clone(), interval))
    }

    /// Replace the canonical candle for one session minute. The caller is
    /// responsible for generation fencing; this store guarantees only one
    /// candle per `(security, session, minute)` identity.
    pub fn upsert_canonical(
        &mut self,
        candle: CanonicalCandle,
        period: KlinePeriod,
        source: CanonicalCandleSource,
    ) {
        let entry = self
            .canonical
            .entry((candle.symbol.as_str().to_string(), period, candle.session))
            .or_default();
        match entry.get(&candle.minute.value()) {
            Some(existing)
                if existing.source == CanonicalCandleSource::Realtime
                    && source == CanonicalCandleSource::Historical => {}
            _ => {
                entry.insert(candle.minute.value(), CanonicalEntry { candle, source });
            }
        }
    }

    /// Convert and merge a K_1M history or UpdateKL result. The domain key
    /// replaces same-minute state, so repeated current-minute pushes cannot
    /// append duplicates. Invalid/out-of-session rows are ignored like the
    /// existing RS hydration boundary.
    pub fn ingest_canonical_result(
        &mut self,
        result: &GetCandlesResult,
        source: CanonicalCandleSource,
    ) {
        self.ingest_canonical_result_with_blanks(result, source, &mut Vec::new());
    }

    pub fn ingest_canonical_result_with_blanks(
        &mut self,
        result: &GetCandlesResult,
        source: CanonicalCandleSource,
        blank_minutes: &mut Vec<(SessionId, u16)>,
    ) {
        if !matches!(result.period, KlinePeriod::Min1 | KlinePeriod::Min3) {
            return;
        }
        for candle in &result.candles {
            if candle.is_blank {
                if let Ok(parsed) = moo::timeline_normalization::parse_timestamp(&candle.time) {
                    if let Ok(minute) = moo_domain::MinuteIndex::from_session_timestamp(
                        SessionId::new(MarketDate::new(
                            parsed.exchange_date.year(),
                            parsed.exchange_date.month() as u8,
                            parsed.exchange_date.day() as u8,
                        )),
                        moo_domain::UtcMillis::from_unix_millis(
                            parsed.exchange_datetime.timestamp_millis(),
                        ),
                    ) {
                        blank_minutes.push((
                            SessionId::new(MarketDate::new(
                                parsed.exchange_date.year(),
                                parsed.exchange_date.month() as u8,
                                parsed.exchange_date.day() as u8,
                            )),
                            minute.value(),
                        ));
                    }
                }
                continue;
            }
            let Some(parsed) = moo::timeline_normalization::parse_timestamp(&candle.time)
                .or_else(|_| {
                    chrono::NaiveDateTime::parse_from_str(&candle.time, "%Y-%m-%d %H:%M")
                        .map_err(|_| moo::timeline_normalization::TimelineNormalizationError::UnsupportedTimestampFormat)
                        .and_then(|naive| {
                            let local = chrono_tz::America::New_York
                                .from_local_datetime(&naive)
                                .single()
                                .ok_or(moo::timeline_normalization::TimelineNormalizationError::UnsupportedTimestampFormat)?;
                            Ok(moo::timeline_normalization::ParsedTimelineTimestamp {
                                exchange_datetime: local,
                                exchange_date: local.date_naive(),
                                exchange_time: local.time(),
                            })
                        })
                })
                .ok()
            else {
                continue;
            };
            let session = SessionId::new(MarketDate::new(
                parsed.exchange_date.year(),
                parsed.exchange_date.month() as u8,
                parsed.exchange_date.day() as u8,
            ));
            if let Ok(canonical) =
                moo::app::runtime::hydration::candle_to_canonical_candle_for_period(
                    &result.security,
                    candle,
                    session,
                    result.period,
                )
            {
                if candle_verify_enabled() {
                    tracing::info!(
                        target = "candle.verify",
                        record = "MOOMOO_SOURCE",
                        symbol = %moo::api::helpers::format_symbol(&result.security),
                        session_date = %format!("{:04}-{:02}-{:02}", session.market_date.year, session.market_date.month, session.market_date.day),
                        native_time_key = %candle.time,
                        slot = canonical.minute.value() / 3,
                        source = ?source,
                        open = canonical.open,
                        high = canonical.high,
                        low = canonical.low,
                        close = canonical.close,
                        volume = canonical.volume,
                        turnover = ?canonical.turnover,
                        "candle.verify.source"
                    );
                }
                self.upsert_canonical(canonical, result.period, source);
            }
        }
    }

    pub fn canonical_snapshot(
        &self,
        security: &Security,
        period: KlinePeriod,
        session: SessionId,
    ) -> Option<Vec<CanonicalCandle>> {
        self.canonical
            .get(&(moo::api::helpers::format_symbol(security), period, session))
            .map(|series| series.values().map(|entry| entry.candle.clone()).collect())
    }

    pub fn canonical_transport_snapshot(
        &self,
        security: &Security,
        period: KlinePeriod,
        session: SessionId,
        generation: u64,
        revision: u64,
        max_slot: Option<u16>,
    ) -> Option<CanonicalCandleSnapshot> {
        let candles: Vec<CanonicalCandle> = self
            .canonical_snapshot(security, period, session)?
            .into_iter()
            .filter(|candle| max_slot.is_none_or(|max| candle.minute.value() / 3 <= max))
            .collect();
        if candle_verify_enabled() {
            for candle in &candles {
                tracing::info!(
                    target = "candle.verify",
                    record = "APP_NATIVE_STATE",
                    symbol = %moo::api::helpers::format_symbol(security),
                    session_date = %format!("{:04}-{:02}-{:02}", session.market_date.year, session.market_date.month, session.market_date.day),
                    native_time_key = ?candle.minute.value(),
                    slot = candle.minute.value() / 3,
                    source = "snapshot",
                    open = candle.open,
                    high = candle.high,
                    low = candle.low,
                    close = candle.close,
                    volume = candle.volume,
                    turnover = ?candle.turnover,
                    generation,
                    revision,
                    "candle.verify.app"
                );
            }
        }
        Some(CanonicalCandleSnapshot {
            symbol: security.clone(),
            session: format!(
                "{:04}-{:02}-{:02}",
                session.market_date.year, session.market_date.month, session.market_date.day
            ),
            generation,
            revision,
            status: CandleDataStatus::Ready,
            candles,
            blank_minutes: Vec::new(),
        })
    }

    pub fn len(&self) -> usize {
        self.series.len()
    }

    pub fn is_empty(&self) -> bool {
        self.series.is_empty()
    }

    /// Current-date data can be reused; empty or prior-date-only data must be refreshed.
    pub fn has_date(&self, security: &Security, interval: KlinePeriod, date: &str) -> bool {
        self.get(security, interval).is_some_and(|series| {
            series
                .iter()
                .any(|candle| candle.time_key.starts_with(date))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_candle(time: &str, close: f64) -> KlineCandle {
        KlineCandle {
            security: Security::new(moo::Market::Us, "AAPL"),
            interval: KlinePeriod::Min1,
            time_key: time.to_string(),
            open: close - 1.0,
            high: close,
            low: close - 2.0,
            close,
            volume: None,
            turnover: None,
            is_blank: false,
            update_time: None,
        }
    }

    #[test]
    fn upsert_new_appends() {
        let mut cache = KlineCache::new();
        cache.upsert(
            Security::new(moo::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(
            Security::new(moo::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:31", 101.0),
        );
        let series = cache
            .get(&Security::new(moo::Market::Us, "AAPL"), KlinePeriod::Min1)
            .unwrap();
        assert_eq!(series.len(), 2);
    }

    #[test]
    fn same_time_key_replaces() {
        let mut cache = KlineCache::new();
        cache.upsert(
            Security::new(moo::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(Security::new(moo::Market::Us, "AAPL"), KlinePeriod::Min1, {
            let mut c = sample_candle("09:30", 105.0);
            c.open = 100.0;
            c
        });
        let series = cache
            .get(&Security::new(moo::Market::Us, "AAPL"), KlinePeriod::Min1)
            .unwrap();
        assert_eq!(series.len(), 1);
        assert!((series[0].close - 105.0).abs() < 0.01);
    }

    fn canonical_view(time: &str, close: f64) -> moo::CandleView {
        moo::CandleView {
            is_blank: false,
            time: time.to_string(),
            open: (close - 1.0).to_string(),
            high: (close + 1.0).to_string(),
            low: (close - 2.0).to_string(),
            close: close.to_string(),
            volume: 10,
            turnover: Some("100.0".to_string()),
        }
    }

    #[test]
    fn ingest_native_min3_history_and_realtime_replaces_same_slot() {
        let security = Security::new(moo::Market::Us, "AAPL");
        let session = SessionId::new(moo_domain::MarketDate::new(2024, 1, 2));
        let historical = moo::GetCandlesResult {
            security: security.clone(),
            period: KlinePeriod::Min3,
            candles: vec![canonical_view("2024-01-02 09:33:00", 100.0)],
            update_time: None,
            freshness: None,
        };
        let mut cache = KlineCache::new();
        cache.ingest_canonical_result(&historical, CanonicalCandleSource::Historical);
        let realtime = moo::GetCandlesResult {
            candles: vec![canonical_view("2024-01-02 09:33:00", 105.0)],
            ..historical
        };
        cache.ingest_canonical_result(&realtime, CanonicalCandleSource::Realtime);
        let output = cache
            .canonical_snapshot(&security, KlinePeriod::Min3, session)
            .unwrap();
        assert_eq!(output.len(), 1);
        assert_eq!(output[0].close, 105.0);
    }

    #[test]
    fn canonical_same_minute_replaces_and_history_does_not_regress_realtime() {
        let security = Security::new(moo::Market::Us, "AAPL");
        let session = SessionId::new(moo_domain::MarketDate::new(2024, 1, 2));
        let symbol = moo_domain::Symbol::parse_qualified("US.AAPL").unwrap();
        let minute = moo_domain::MinuteIndex::try_new(31).unwrap();
        let make = |close: f64| {
            CanonicalCandle::try_new(
                symbol.clone(),
                session,
                minute,
                100.0,
                105.0,
                99.0,
                close,
                10,
                None,
            )
            .unwrap()
        };
        let mut cache = KlineCache::new();
        cache.upsert_canonical(
            make(101.0),
            KlinePeriod::Min1,
            CanonicalCandleSource::Historical,
        );
        cache.upsert_canonical(
            make(103.0),
            KlinePeriod::Min1,
            CanonicalCandleSource::Realtime,
        );
        cache.upsert_canonical(
            make(101.5),
            KlinePeriod::Min1,
            CanonicalCandleSource::Historical,
        );
        let snapshot = cache
            .canonical_snapshot(&security, KlinePeriod::Min1, session)
            .unwrap();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].close, 103.0);
    }

    #[test]
    fn cache_is_bounded() {
        let mut cache = KlineCache::new();
        for i in 0..1200 {
            cache.upsert(
                Security::new(moo::Market::Us, "AAPL"),
                KlinePeriod::Min1,
                sample_candle(&format!("t{i}"), 100.0 + i as f64),
            );
        }
        let series = cache
            .get(&Security::new(moo::Market::Us, "AAPL"), KlinePeriod::Min1)
            .unwrap();
        assert!(series.len() <= MAX_CACHE_ENTRIES);
    }

    #[test]
    fn securities_are_isolated() {
        let mut cache = KlineCache::new();
        cache.upsert(
            Security::new(moo::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(
            Security::new(moo::Market::Us, "SPY"),
            KlinePeriod::Min1,
            sample_candle("09:30", 500.0),
        );
        assert_eq!(
            cache
                .get(&Security::new(moo::Market::Us, "AAPL"), KlinePeriod::Min1)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            cache
                .get(&Security::new(moo::Market::Us, "SPY"), KlinePeriod::Min1)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn intervals_are_isolated() {
        let mut cache = KlineCache::new();
        cache.upsert(
            Security::new(moo::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(
            Security::new(moo::Market::Us, "AAPL"),
            KlinePeriod::Min5,
            sample_candle("09:30", 101.0),
        );
        assert_eq!(
            cache
                .get(&Security::new(moo::Market::Us, "AAPL"), KlinePeriod::Min1)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            cache
                .get(&Security::new(moo::Market::Us, "AAPL"), KlinePeriod::Min5)
                .unwrap()
                .len(),
            1
        );
    }
}
