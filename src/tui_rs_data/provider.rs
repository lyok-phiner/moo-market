use moo_domain::{MinuteIndex, RS1mSample, Symbol};

use crate::rs_store::RSStore;

/// Range of visible minutes in the TUI viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleRange {
    pub start_minute: u16,
    pub end_minute: u16,
}

impl VisibleRange {
    pub fn new(start_minute: u16, end_minute: u16) -> Self {
        Self {
            start_minute: start_minute.min(end_minute),
            end_minute: end_minute.max(start_minute),
        }
    }

    pub fn full_session() -> Self {
        Self {
            start_minute: 0,
            end_minute: 389,
        }
    }

    pub fn len(&self) -> usize {
        (self.end_minute - self.start_minute + 1) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn contains(&self, minute: u16) -> bool {
        minute >= self.start_minute && minute <= self.end_minute
    }
}

/// Immutable snapshot of RS curve data for one symbol within a visible range.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveSnapshot {
    pub symbol: Symbol,
    pub range: VisibleRange,
    pub samples: Vec<Option<RS1mSample>>,
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
    pub last_value: Option<f64>,
}

/// Read-only data provider between RSStore and TUI.
/// The TUI never reads RSStore directly.
#[derive(Debug, Clone)]
pub struct RSCurveDataProvider {
    store: RSStore,
}

impl RSCurveDataProvider {
    pub fn new(store: RSStore) -> Self {
        Self { store }
    }

    /// Query a symbol's RS curve within a visible range.
    pub fn query(&self, symbol: &Symbol, range: VisibleRange) -> CurveSnapshot {
        let mut samples = Vec::with_capacity(range.len());
        let mut min_value: Option<f64> = None;
        let mut max_value: Option<f64> = None;
        let mut last_value: Option<f64> = None;

        for raw in range.start_minute..=range.end_minute {
            if let Ok(minute) = MinuteIndex::try_new(raw) {
                let sample = self.store.get_sample(symbol, minute).cloned();
                if let Some(ref s) = sample {
                    if let Some(val) = s.value {
                        let decimal = val.as_decimal();
                        min_value = Some(min_value.map_or(decimal, |m| m.min(decimal)));
                        max_value = Some(max_value.map_or(decimal, |m| m.max(decimal)));
                        last_value = Some(decimal);
                    }
                }
                samples.push(sample);
            }
        }

        CurveSnapshot {
            symbol: symbol.clone(),
            range,
            samples,
            min_value,
            max_value,
            last_value,
        }
    }

    /// Query the full session (all 390 minutes).
    pub fn query_full(&self, symbol: &Symbol) -> CurveSnapshot {
        self.query(symbol, VisibleRange::full_session())
    }

    /// Check if a symbol has data.
    pub fn has_data(&self, symbol: &Symbol) -> bool {
        let check = |idx: u16| -> bool {
            MinuteIndex::try_new(idx)
                .ok()
                .and_then(|m| self.store.get_sample(symbol, m))
                .is_some()
        };
        check(0) || check(389)
    }

    /// List symbols available in the provider.
    pub fn symbols(&self) -> Vec<Symbol> {
        self.store.symbols()
    }

    /// Replace the underlying store (e.g., on session change).
    pub fn set_store(&mut self, store: RSStore) {
        self.store = store;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rs_store::RSStore;
    use moo_domain::{RS1mSampleStatus, Rs1mValue, UtcMillis};

    fn setup_store() -> RSStore {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();
        let bench = Symbol::parse("QQQ").unwrap();

        for i in (0..10).step_by(2) {
            let minute = MinuteIndex::try_new(i).unwrap();
            let value = (i as f64) * 0.001;
            let sample = RS1mSample {
                symbol: sym.clone(),
                benchmark: bench.clone(),
                minute_ts: UtcMillis::from_unix_millis(i as i64 * 60_000),
                value: Some(Rs1mValue::try_new(value).unwrap()),
                symbol_return: Some(value),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            };
            store.insert_sample(sym.clone(), minute, sample);
        }
        store
    }

    #[test]
    fn single_symbol_query() {
        let store = setup_store();
        let provider = RSCurveDataProvider::new(store);
        let symbol = Symbol::parse("AAPL").unwrap();

        let snapshot = provider.query(&symbol, VisibleRange::new(0, 9));
        assert_eq!(snapshot.symbol.as_str(), "AAPL");
        // Only even minutes have data (0, 2, 4, 6, 8)
        let present: Vec<_> = snapshot.samples.iter().filter(|s| s.is_some()).collect();
        assert_eq!(present.len(), 5);
        assert!(snapshot.min_value.is_some());
        assert!(snapshot.max_value.is_some());
    }

    #[test]
    fn visible_window_returns_correct_range() {
        let store = setup_store();
        let provider = RSCurveDataProvider::new(store);
        let symbol = Symbol::parse("AAPL").unwrap();

        let snapshot = provider.query(&symbol, VisibleRange::new(2, 5));
        assert_eq!(snapshot.range.start_minute, 2);
        assert_eq!(snapshot.range.end_minute, 5);
        assert_eq!(snapshot.samples.len(), 4); // minutes 2, 3, 4, 5
    }

    #[test]
    fn empty_series_returns_empty_snapshot() {
        let store = RSStore::new();
        let provider = RSCurveDataProvider::new(store);
        let symbol = Symbol::parse("UNKNOWN").unwrap();

        let snapshot = provider.query(&symbol, VisibleRange::new(0, 5));
        assert!(snapshot.min_value.is_none());
        assert!(snapshot.max_value.is_none());
        assert!(snapshot.last_value.is_none());
        assert_eq!(snapshot.samples.iter().filter(|s| s.is_some()).count(), 0);
    }

    #[test]
    fn snapshot_has_correct_extremes() {
        let store = setup_store();
        let provider = RSCurveDataProvider::new(store);
        let symbol = Symbol::parse("AAPL").unwrap();

        let snapshot = provider.query_full(&symbol);
        // Values: 0.0, 0.002, 0.004, 0.006, 0.008
        assert!((snapshot.min_value.unwrap() - 0.000).abs() < 1e-12);
        assert!((snapshot.max_value.unwrap() - 0.008).abs() < 1e-12);
        assert!((snapshot.last_value.unwrap() - 0.008).abs() < 1e-12);
    }

    #[test]
    fn full_session_has_390_slots() {
        let store = setup_store();
        let provider = RSCurveDataProvider::new(store);
        let symbol = Symbol::parse("AAPL").unwrap();

        let snapshot = provider.query_full(&symbol);
        assert_eq!(snapshot.samples.len(), 390);
    }

    #[test]
    fn has_data_returns_true_for_symbol_with_data() {
        let store = setup_store();
        let provider = RSCurveDataProvider::new(store);
        assert!(provider.has_data(&Symbol::parse("AAPL").unwrap()));
        assert!(!provider.has_data(&Symbol::parse("UNKNOWN").unwrap()));
    }

    #[test]
    fn set_store_replaces_data() {
        let store1 = setup_store();
        let mut provider = RSCurveDataProvider::new(store1);
        assert!(provider.has_data(&Symbol::parse("AAPL").unwrap()));

        let store2 = RSStore::new();
        provider.set_store(store2);
        assert!(!provider.has_data(&Symbol::parse("AAPL").unwrap()));
    }
}
