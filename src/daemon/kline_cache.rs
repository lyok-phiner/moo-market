//! Normalized K_1M candle cache.
//!
//! Stores per-security, per-interval normalized `KlineCandle` entries
//! from GetKL history and UpdateKL pushes. Bounded to 1000 entries per
//! security/interval key.

use std::collections::{HashMap, VecDeque};

use crate::api::{KlinePeriod, Security};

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

/// Bounded in-memory K-line candle cache, keyed by `(Security, KlinePeriod)`.
#[derive(Debug, Clone)]
pub struct KlineCache {
    series: HashMap<(Security, KlinePeriod), VecDeque<KlineCandle>>,
}

impl KlineCache {
    pub fn new() -> Self {
        Self {
            series: HashMap::new(),
        }
    }

    /// Insert or update a candle. If a candle with the same `time_key` already
    /// exists it is replaced in place; otherwise it is appended.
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

    pub fn len(&self) -> usize {
        self.series.len()
    }

    pub fn is_empty(&self) -> bool {
        self.series.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_candle(time: &str, close: f64) -> KlineCandle {
        KlineCandle {
            security: Security::new(crate::Market::Us, "AAPL"),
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
            Security::new(crate::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(
            Security::new(crate::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:31", 101.0),
        );
        let series = cache
            .get(&Security::new(crate::Market::Us, "AAPL"), KlinePeriod::Min1)
            .unwrap();
        assert_eq!(series.len(), 2);
    }

    #[test]
    fn same_time_key_replaces() {
        let mut cache = KlineCache::new();
        cache.upsert(
            Security::new(crate::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(
            Security::new(crate::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            {
                let mut c = sample_candle("09:30", 105.0);
                c.open = 100.0;
                c
            },
        );
        let series = cache
            .get(&Security::new(crate::Market::Us, "AAPL"), KlinePeriod::Min1)
            .unwrap();
        assert_eq!(series.len(), 1);
        assert!((series[0].close - 105.0).abs() < 0.01);
    }

    #[test]
    fn cache_is_bounded() {
        let mut cache = KlineCache::new();
        for i in 0..1200 {
            cache.upsert(
                Security::new(crate::Market::Us, "AAPL"),
                KlinePeriod::Min1,
                sample_candle(&format!("t{i}"), 100.0 + i as f64),
            );
        }
        let series = cache
            .get(&Security::new(crate::Market::Us, "AAPL"), KlinePeriod::Min1)
            .unwrap();
        assert!(series.len() <= MAX_CACHE_ENTRIES);
    }

    #[test]
    fn securities_are_isolated() {
        let mut cache = KlineCache::new();
        cache.upsert(
            Security::new(crate::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(
            Security::new(crate::Market::Us, "SPY"),
            KlinePeriod::Min1,
            sample_candle("09:30", 500.0),
        );
        assert_eq!(
            cache
                .get(&Security::new(crate::Market::Us, "AAPL"), KlinePeriod::Min1)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            cache
                .get(&Security::new(crate::Market::Us, "SPY"), KlinePeriod::Min1)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn intervals_are_isolated() {
        let mut cache = KlineCache::new();
        cache.upsert(
            Security::new(crate::Market::Us, "AAPL"),
            KlinePeriod::Min1,
            sample_candle("09:30", 100.0),
        );
        cache.upsert(
            Security::new(crate::Market::Us, "AAPL"),
            KlinePeriod::Min5,
            sample_candle("09:30", 101.0),
        );
        assert_eq!(
            cache
                .get(&Security::new(crate::Market::Us, "AAPL"), KlinePeriod::Min1)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            cache
                .get(&Security::new(crate::Market::Us, "AAPL"), KlinePeriod::Min5)
                .unwrap()
                .len(),
            1
        );
    }
}
