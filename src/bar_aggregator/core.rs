use std::collections::HashMap;

use moo_domain::{DomainError, OneMinuteBar, Symbol, UtcMillis};

use crate::normalizer::{NormalizedMarketEvent, NormalizedPayload};

/// Accumulates OHLCVT data for one symbol within a single minute bucket.
#[derive(Debug, Clone, PartialEq)]
pub struct MinuteBucket {
    pub symbol: Symbol,
    pub minute_ts: UtcMillis,
    pub session_id: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
    pub tick_count: u64,
}

impl MinuteBucket {
    pub fn new(
        symbol: Symbol,
        minute_ts: UtcMillis,
        session_id: String,
        price: f64,
        volume: u64,
    ) -> Self {
        Self {
            symbol,
            minute_ts,
            session_id,
            open: price,
            high: price,
            low: price,
            close: price,
            volume,
            tick_count: 1,
        }
    }

    /// Update OHLCV with a new price and volume.
    pub fn update(&mut self, price: f64, volume: u64) {
        self.high = self.high.max(price);
        self.low = self.low.min(price);
        self.close = price;
        self.volume = self.volume.saturating_add(volume);
        self.tick_count += 1;
    }

    /// Convert to a canonical OneMinuteBar.
    pub fn into_bar(self) -> Result<OneMinuteBar, DomainError> {
        OneMinuteBar::try_new(
            self.symbol,
            self.minute_ts,
            self.session_id,
            self.open,
            self.high,
            self.low,
            self.close,
            self.volume as i64,
        )
    }

    pub fn is_same_minute(&self, minute_ts: UtcMillis) -> bool {
        self.minute_ts == minute_ts
    }
}

/// Outcome when a bucket is rolled over (completed).
#[derive(Debug, Clone, PartialEq)]
pub struct RolloverOutcome {
    pub bar: OneMinuteBar,
    pub tick_count: u64,
}

/// Aggregates NormalizedMarketEvent values into OneMinuteBar instances.
/// Manages multiple symbol buckets concurrently.
#[derive(Debug, Clone)]
pub struct BarAggregator {
    buckets: HashMap<String, MinuteBucket>,
    session_id: String,
}

impl BarAggregator {
    pub fn new(session_id: impl Into<String>) -> Self {
        Self {
            buckets: HashMap::new(),
            session_id: session_id.into(),
        }
    }

    /// Determine the minute-aligned timestamp for a given millisecond timestamp.
    pub fn minute_ts(raw_ms: u64) -> UtcMillis {
        UtcMillis::from_unix_millis(((raw_ms / 60_000) * 60_000) as i64)
    }

    /// Ingest a normalized market event. Returns a completed bar if the minute rolled over.
    pub fn ingest(&mut self, event: &NormalizedMarketEvent) -> Option<RolloverOutcome> {
        let (price, volume) = match &event.payload {
            NormalizedPayload::QuoteData {
                last_price, volume, ..
            } => {
                let price = last_price.as_deref().and_then(|p| p.parse::<f64>().ok())?;
                let vol = volume.unwrap_or(0).max(0) as u64;
                (price, vol)
            }
            NormalizedPayload::TradeData { price, volume, .. } => {
                let p = price.as_deref().and_then(|v| v.parse::<f64>().ok())?;
                let vol = volume.unwrap_or(0).max(0) as u64;
                (p, vol)
            }
            _ => return None,
        };

        let event_minute = Self::minute_ts(event.timestamp_ms);
        let key = event.security.clone();

        let mut outcome = None;

        if let Some(bucket) = self.buckets.get(&key) {
            if !bucket.is_same_minute(event_minute) {
                // Roll over the old bucket
                if let Ok(bar) = bucket.clone().into_bar() {
                    let tick_count = bucket.tick_count;
                    outcome = Some(RolloverOutcome { bar, tick_count });
                }
                // Replace with new bucket
                let sym = Symbol::parse(&event.security).ok();
                if let Some(sym) = sym {
                    self.buckets.insert(
                        key,
                        MinuteBucket::new(
                            sym,
                            event_minute,
                            self.session_id.clone(),
                            price,
                            volume,
                        ),
                    );
                }
                return outcome;
            }
        }

        // Update existing bucket or create new one (without double-counting)
        let sym = Symbol::parse(&event.security).ok();
        if let Some(sym) = sym {
            use std::collections::hash_map::Entry;
            match self.buckets.entry(key) {
                Entry::Occupied(mut entry) => {
                    if entry.get().is_same_minute(event_minute) {
                        entry.get_mut().update(price, volume);
                    }
                }
                Entry::Vacant(entry) => {
                    entry.insert(MinuteBucket::new(
                        sym,
                        event_minute,
                        self.session_id.clone(),
                        price,
                        volume,
                    ));
                }
            }
        }

        outcome
    }

    /// Finalize all pending buckets, returning completed bars.
    pub fn finalize_all(&mut self) -> Vec<RolloverOutcome> {
        let mut results = Vec::new();
        let keys: Vec<String> = self.buckets.keys().cloned().collect();
        for key in keys {
            if let Some(bucket) = self.buckets.remove(&key) {
                if let Ok(bar) = bucket.clone().into_bar() {
                    results.push(RolloverOutcome {
                        bar,
                        tick_count: bucket.tick_count,
                    });
                }
            }
        }
        results
    }

    pub fn active_bucket(&self, security: &str) -> Option<&MinuteBucket> {
        self.buckets.get(security)
    }

    pub fn active_bucket_count(&self) -> usize {
        self.buckets.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normalizer::EventNormalizer;

    fn quote_event(security: &str, price: &str, volume: i64) -> NormalizedMarketEvent {
        let normalizer = EventNormalizer;
        normalizer
            .normalize(
                security,
                "BasicQuote",
                format!("quote:{price}|{volume}|+0%").as_bytes(),
            )
            .unwrap()
    }

    #[allow(dead_code)]
    fn trade_event(security: &str, price: &str, volume: i64) -> NormalizedMarketEvent {
        let normalizer = EventNormalizer;
        normalizer
            .normalize(
                security,
                "Ticker",
                format!("trade:{price}|{volume}|Buy").as_bytes(),
            )
            .unwrap()
    }

    #[test]
    fn first_tick_creates_bucket() {
        let mut agg = BarAggregator::new("session-1");
        assert_eq!(agg.active_bucket_count(), 0);

        let event = quote_event("AAPL", "150.25", 100);
        let result = agg.ingest(&event);
        assert!(result.is_none());
        assert_eq!(agg.active_bucket_count(), 1);

        let bucket = agg.active_bucket("AAPL").unwrap();
        assert_eq!(bucket.open, 150.25);
        assert_eq!(bucket.high, 150.25);
        assert_eq!(bucket.low, 150.25);
        assert_eq!(bucket.close, 150.25);
        assert_eq!(bucket.volume, 100);
        assert_eq!(bucket.tick_count, 1);
    }

    #[test]
    fn ohlc_update() {
        let mut agg = BarAggregator::new("session-1");
        agg.ingest(&quote_event("AAPL", "150.00", 100));
        agg.ingest(&quote_event("AAPL", "151.00", 200));
        agg.ingest(&quote_event("AAPL", "149.50", 50));
        agg.ingest(&quote_event("AAPL", "150.75", 150));

        let bucket = agg.active_bucket("AAPL").unwrap();
        assert_eq!(bucket.open, 150.00);
        assert_eq!(bucket.high, 151.00);
        assert_eq!(bucket.low, 149.50);
        assert_eq!(bucket.close, 150.75);
        assert_eq!(bucket.volume, 500);
        assert_eq!(bucket.tick_count, 4);
    }

    #[test]
    fn minute_rollover() {
        let mut agg = BarAggregator::new("session-1");

        let mut event = quote_event("AAPL", "150.00", 100);
        event.timestamp_ms = 60_000; // minute 1
        agg.ingest(&event);

        let mut event = quote_event("AAPL", "151.00", 200);
        event.timestamp_ms = 120_000; // minute 2
        let rollover = agg.ingest(&event);

        assert!(rollover.is_some());
        let outcome = rollover.unwrap();
        assert_eq!(outcome.bar.open, 150.00);
        assert_eq!(outcome.bar.close, 150.00);
        assert_eq!(outcome.tick_count, 1);

        // New bucket for minute 2
        let bucket = agg.active_bucket("AAPL").unwrap();
        assert_eq!(bucket.open, 151.00);
        assert_eq!(bucket.tick_count, 1);
    }

    #[test]
    fn volume_accumulation() {
        let mut agg = BarAggregator::new("session-1");
        agg.ingest(&quote_event("AAPL", "150.00", 100));
        agg.ingest(&quote_event("AAPL", "150.50", 200));
        agg.ingest(&quote_event("AAPL", "151.00", 300));

        let bucket = agg.active_bucket("AAPL").unwrap();
        assert_eq!(bucket.volume, 600);
    }

    #[test]
    fn multi_symbol_isolation() {
        let mut agg = BarAggregator::new("session-1");
        agg.ingest(&quote_event("AAPL", "150.00", 100));
        agg.ingest(&quote_event("QQQ", "300.00", 200));
        agg.ingest(&quote_event("AAPL", "151.00", 50));

        assert_eq!(agg.active_bucket_count(), 2);
        let aapl = agg.active_bucket("AAPL").unwrap();
        let qqq = agg.active_bucket("QQQ").unwrap();
        assert_eq!(aapl.close, 151.00);
        assert_eq!(qqq.close, 300.00);
    }

    #[test]
    fn non_price_events_are_ignored() {
        let mut agg = BarAggregator::new("session-1");
        let normalizer = EventNormalizer;
        let event = normalizer
            .normalize("AAPL", "BasicQuote", b"ack:true")
            .unwrap();
        let result = agg.ingest(&event);
        assert!(result.is_none());
        assert_eq!(agg.active_bucket_count(), 0);
    }

    #[test]
    fn finalize_all_clears_buckets() {
        let mut agg = BarAggregator::new("session-1");
        agg.ingest(&quote_event("AAPL", "150.00", 100));
        agg.ingest(&quote_event("QQQ", "300.00", 200));

        assert_eq!(agg.active_bucket_count(), 2);
        let results = agg.finalize_all();
        assert_eq!(results.len(), 2);
        assert_eq!(agg.active_bucket_count(), 0);
    }

    #[test]
    fn rollover_produces_valid_bar() {
        let mut agg = BarAggregator::new("session-1");

        let mut event = quote_event("AAPL", "150.00", 100);
        event.timestamp_ms = 60_000;
        agg.ingest(&event);

        let mut event = quote_event("AAPL", "151.00", 200);
        event.timestamp_ms = 120_000;
        let outcome = agg.ingest(&event).unwrap();

        assert!(outcome.bar.high >= outcome.bar.low);
        assert!(outcome.bar.close > 0.0);
        assert_eq!(outcome.bar.volume, 100);
    }
}
