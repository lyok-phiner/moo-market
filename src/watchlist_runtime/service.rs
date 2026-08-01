use std::collections::HashMap;

use moo_domain::{MinuteIndex, RS1mSample, RS1mSampleStatus, Symbol, UtcMillis};

use crate::tui_rs_data::{RSCurveDataProvider, VisibleRange};

/// One watchlist entry with resolved benchmark and latest RS data.
#[derive(Debug, Clone, PartialEq)]
pub struct WatchlistEntry {
    pub symbol: Symbol,
    pub benchmark: Symbol,
    pub latest_rs: Option<RS1mSample>,
    pub rank: Option<u32>,
}

/// Immutable snapshot of the watchlist at a point in time.
#[derive(Debug, Clone, PartialEq)]
pub struct WatchlistSnapshot {
    pub entries: Vec<WatchlistEntry>,
    pub generated_at: UtcMillis,
}

/// Production watchlist service consuming RS1m core data.
///
/// Owns symbol registration and provides read-only snapshots.
/// Does NOT access RSStore directly — uses RSCurveDataProvider.
#[derive(Debug, Clone)]
pub struct WatchlistService {
    symbols: HashMap<Symbol, Symbol>, // tracked → benchmark
    entries: Vec<WatchlistEntry>,
}

impl WatchlistService {
    pub fn new() -> Self {
        Self {
            symbols: HashMap::new(),
            entries: Vec::new(),
        }
    }

    /// Register a tracked symbol with its resolved benchmark.
    pub fn add_symbol(&mut self, tracked: Symbol, benchmark: Symbol) {
        self.symbols.insert(tracked, benchmark);
        self.rebuild_entries();
    }

    /// Remove a tracked symbol.
    pub fn remove_symbol(&mut self, tracked: &Symbol) {
        self.symbols.remove(tracked);
        self.rebuild_entries();
    }

    /// Check if a symbol is tracked.
    pub fn has_symbol(&self, tracked: &Symbol) -> bool {
        self.symbols.contains_key(tracked)
    }

    /// Number of tracked symbols.
    pub fn len(&self) -> usize {
        self.symbols.len()
    }
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }

    /// Get the benchmark for a tracked symbol.
    pub fn benchmark_for(&self, tracked: &Symbol) -> Option<&Symbol> {
        self.symbols.get(tracked)
    }

    /// Generate an immutable snapshot from a read-only data provider.
    /// The provider is read-only — the service never accesses RSStore directly.
    pub fn snapshot(&self, provider: &RSCurveDataProvider) -> WatchlistSnapshot {
        let mut entries = Vec::new();

        for (tracked, benchmark) in &self.symbols {
            let latest_rs = Self::latest_sample(provider, tracked);
            entries.push(WatchlistEntry {
                symbol: tracked.clone(),
                benchmark: benchmark.clone(),
                latest_rs,
                rank: None,
            });
        }

        // Sort by symbol for deterministic order
        entries.sort_by(|a, b| a.symbol.as_str().cmp(b.symbol.as_str()));

        WatchlistSnapshot {
            generated_at: UtcMillis::from_unix_millis(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
            ),
            entries,
        }
    }

    /// Get the latest valid RS sample for a symbol from the provider.
    fn latest_sample(provider: &RSCurveDataProvider, symbol: &Symbol) -> Option<RS1mSample> {
        // Scan from the last minute backwards to find the latest valid sample
        for i in (0..390u16).rev() {
            if MinuteIndex::try_new(i).is_ok() {
                let snapshot = provider.query(symbol, VisibleRange::new(i, i));
                if let Some(sample) = snapshot.samples.first().and_then(|s| s.as_ref()) {
                    if sample.status == RS1mSampleStatus::Valid {
                        return Some(sample.clone());
                    }
                }
            }
        }
        None
    }

    /// Compute ranks and return a snapshot with rankings.
    pub fn ranked_snapshot(&self, provider: &RSCurveDataProvider) -> WatchlistSnapshot {
        let mut snapshot = self.snapshot(provider);

        // Rank by RS value descending (best relative strength first)
        let mut ranked: Vec<usize> = (0..snapshot.entries.len()).collect();
        ranked.sort_by(|&a, &b| {
            let va = snapshot.entries[a]
                .latest_rs
                .as_ref()
                .and_then(|s| s.value)
                .map(|v| v.as_decimal())
                .unwrap_or(f64::NEG_INFINITY);
            let vb = snapshot.entries[b]
                .latest_rs
                .as_ref()
                .and_then(|s| s.value)
                .map(|v| v.as_decimal())
                .unwrap_or(f64::NEG_INFINITY);
            vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal)
        });

        for (pos, idx) in ranked.iter().enumerate() {
            snapshot.entries[*idx].rank = Some((pos + 1) as u32);
        }

        snapshot
    }

    fn rebuild_entries(&mut self) {
        self.entries = self
            .symbols
            .iter()
            .map(|(tracked, benchmark)| WatchlistEntry {
                symbol: tracked.clone(),
                benchmark: benchmark.clone(),
                latest_rs: None,
                rank: None,
            })
            .collect();
    }
}

impl Default for WatchlistService {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rs_store::RSStore;
    use moo_domain::Rs1mValue;

    fn setup_provider() -> RSCurveDataProvider {
        let mut store = RSStore::new();
        let aapl = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();
        let spy = Symbol::parse("SPY").unwrap();

        // Insert samples for AAPL and SPY
        for (sym, val) in &[(&aapl, 0.005), (&spy, 0.010)] {
            let minute = MinuteIndex::try_new(389).unwrap(); // last minute
            let sample = RS1mSample {
                symbol: (*sym).clone(),
                benchmark: qqq.clone(),
                minute_ts: UtcMillis::from_unix_millis(389 * 60_000),
                value: Some(Rs1mValue::try_new(*val).unwrap()),
                symbol_return: Some(*val),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            };
            store.insert_sample((*sym).clone(), minute, sample);
        }

        RSCurveDataProvider::new(store)
    }

    fn make_service() -> WatchlistService {
        let mut svc = WatchlistService::new();
        svc.add_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
        svc.add_symbol(Symbol::parse("SPY").unwrap(), Symbol::parse("QQQ").unwrap());
        svc
    }

    #[test]
    fn new_service_is_empty() {
        let svc = WatchlistService::new();
        assert!(svc.is_empty());
        assert_eq!(svc.len(), 0);
    }

    #[test]
    fn add_symbol_increases_count() {
        let mut svc = WatchlistService::new();
        svc.add_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
        assert_eq!(svc.len(), 1);
        assert!(svc.has_symbol(&Symbol::parse("AAPL").unwrap()));
    }

    #[test]
    fn remove_symbol_decreases_count() {
        let mut svc = make_service();
        assert_eq!(svc.len(), 2);
        svc.remove_symbol(&Symbol::parse("AAPL").unwrap());
        assert_eq!(svc.len(), 1);
        assert!(!svc.has_symbol(&Symbol::parse("AAPL").unwrap()));
    }

    #[test]
    fn snapshot_returns_all_symbols() {
        let svc = make_service();
        let provider = setup_provider();
        let snap = svc.snapshot(&provider);
        assert_eq!(snap.entries.len(), 2);
    }

    #[test]
    fn snapshot_contains_latest_rs() {
        let svc = make_service();
        let provider = setup_provider();
        let snap = svc.snapshot(&provider);
        for entry in &snap.entries {
            if entry.symbol.as_str() == "AAPL" {
                assert!(entry.latest_rs.is_some());
            }
        }
    }

    #[test]
    fn ranked_snapshot_orders_by_rs() {
        let svc = make_service();
        let provider = setup_provider();
        let snap = svc.ranked_snapshot(&provider);
        // SPY has higher RS (0.010) than AAPL (0.005), so SPY should be rank 1
        let spy_entry = snap
            .entries
            .iter()
            .find(|e| e.symbol.as_str() == "SPY")
            .unwrap();
        let aapl_entry = snap
            .entries
            .iter()
            .find(|e| e.symbol.as_str() == "AAPL")
            .unwrap();
        assert_eq!(spy_entry.rank, Some(1));
        assert_eq!(aapl_entry.rank, Some(2));
    }

    #[test]
    fn benchmark_for_returns_resolved() {
        let svc = make_service();
        assert_eq!(
            svc.benchmark_for(&Symbol::parse("AAPL").unwrap())
                .unwrap()
                .as_str(),
            "QQQ"
        );
    }

    #[test]
    fn service_reads_provider_not_store() {
        let svc = make_service();
        let provider = setup_provider();
        let snap = svc.snapshot(&provider);
        // Verify we can query the provider directly (no RSStore dependency)
        let _ = provider.has_data(&Symbol::parse("AAPL").unwrap());
        assert_eq!(snap.entries.len(), 2);
    }
}
