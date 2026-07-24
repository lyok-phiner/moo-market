use std::collections::HashMap;

use moo_domain::{MinuteIndex, Symbol};

use crate::rs_pipeline::IncrementalRSUpdatePipeline;
use crate::rs_store::RSStore;
use crate::session_cache_query::SessionCacheReader;

/// Outcome of a single runtime update cycle.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeUpdateOutcome {
    pub tracked: Symbol,
    pub minute: MinuteIndex,
    pub inserted: bool,
    pub status: String,
}

/// Coordinates runtime updates from completed OneMinuteBar events to RSStore.
///
/// Single runtime entry point for the RS pipeline.
/// Wires together: SessionCache (read) → IncrementalRSUpdatePipeline → RSStore (write).
#[derive(Debug, Clone)]
pub struct RSRuntimeCoordinator {
    pipeline: IncrementalRSUpdatePipeline,
    /// Maps tracked symbols to their resolved benchmark.
    benchmark_map: HashMap<Symbol, Symbol>,
}

impl RSRuntimeCoordinator {
    pub fn new() -> Self {
        Self {
            pipeline: IncrementalRSUpdatePipeline,
            benchmark_map: HashMap::new(),
        }
    }

    /// Set or update the benchmark mapping for a tracked symbol.
    pub fn set_benchmark(&mut self, tracked: Symbol, benchmark: Symbol) {
        self.benchmark_map.insert(tracked, benchmark);
    }

    /// Remove a tracked symbol from the coordinator.
    pub fn remove_tracked(&mut self, tracked: &Symbol) {
        self.benchmark_map.remove(tracked);
    }

    /// Get the resolved benchmark for a tracked symbol.
    pub fn benchmark_for(&self, tracked: &Symbol) -> Option<&Symbol> {
        self.benchmark_map.get(tracked)
    }

    /// Handle a completed bar for a tracked symbol.
    /// Reads from SessionCache, computes incremental RS, commits to RSStore.
    pub fn on_tracked_bar(
        &self,
        cache: &impl SessionCacheReader,
        rs_store: &mut RSStore,
        tracked: &Symbol,
        minute: MinuteIndex,
    ) -> Option<RuntimeUpdateOutcome> {
        let benchmark = self.benchmark_map.get(tracked)?.clone();
        let result = self
            .pipeline
            .on_tracked_bar(cache, tracked, &benchmark, minute);
        let outcome = rs_store.insert_sample(tracked.clone(), minute, result.sample);
        Some(RuntimeUpdateOutcome {
            tracked: tracked.clone(),
            minute,
            inserted: outcome != moo_domain::InsertOutcome::Unchanged,
            status: format!("{:?}", outcome),
        })
    }

    /// Handle a completed bar for a benchmark symbol.
    /// Updates all tracked symbols that depend on this benchmark.
    pub fn on_benchmark_bar(
        &self,
        cache: &impl SessionCacheReader,
        rs_store: &mut RSStore,
        benchmark: &Symbol,
        minute: MinuteIndex,
    ) -> Vec<RuntimeUpdateOutcome> {
        let affected: Vec<Symbol> = self
            .benchmark_map
            .iter()
            .filter(|(_, b)| *b == benchmark)
            .map(|(t, _)| t.clone())
            .collect();

        let mut outcomes = Vec::new();
        for tracked in affected {
            let result = self
                .pipeline
                .on_tracked_bar(cache, &tracked, benchmark, minute);
            let outcome = rs_store.insert_sample(tracked.clone(), minute, result.sample);
            outcomes.push(RuntimeUpdateOutcome {
                tracked: tracked.clone(),
                minute,
                inserted: outcome != moo_domain::InsertOutcome::Unchanged,
                status: format!("{:?}", outcome),
            });
        }
        outcomes
    }

    /// Number of tracked symbols registered.
    pub fn tracked_count(&self) -> usize {
        self.benchmark_map.len()
    }
}

impl Default for RSRuntimeCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{MarketDate, OneMinuteBar, SessionCache, SessionId};

    fn setup() -> (SessionCache, RSRuntimeCoordinator, RSStore) {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut cache = SessionCache::new(sid);
        let m0 = MinuteIndex::try_new(0).unwrap();
        let ts = sid.timestamp_for_index(m0);

        let aapl = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();
        let spy = Symbol::parse("SPY").unwrap();

        cache
            .insert_bar(
                OneMinuteBar::try_new(
                    aapl.clone(),
                    ts,
                    "2024-01-02",
                    100.0,
                    101.0,
                    99.0,
                    100.5,
                    100,
                )
                .unwrap(),
            )
            .ok();
        cache
            .insert_bar(
                OneMinuteBar::try_new(
                    qqq.clone(),
                    ts,
                    "2024-01-02",
                    200.0,
                    201.0,
                    199.0,
                    200.5,
                    100,
                )
                .unwrap(),
            )
            .ok();
        cache
            .insert_bar(
                OneMinuteBar::try_new(
                    spy.clone(),
                    ts,
                    "2024-01-02",
                    300.0,
                    301.0,
                    299.0,
                    300.5,
                    100,
                )
                .unwrap(),
            )
            .ok();

        let mut coordinator = RSRuntimeCoordinator::new();
        coordinator.set_benchmark(aapl, qqq.clone());
        coordinator.set_benchmark(spy, qqq);

        let rs_store = RSStore::new();

        (cache, coordinator, rs_store)
    }

    #[test]
    fn tracked_update_commits_to_store() {
        let (cache, coordinator, mut rs_store) = setup();
        let tracked = Symbol::parse("AAPL").unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        let outcome = coordinator.on_tracked_bar(&cache, &mut rs_store, &tracked, m0);
        assert!(outcome.is_some());
        let outcome = outcome.unwrap();
        assert_eq!(outcome.tracked.as_str(), "AAPL");
        assert!(outcome.inserted);

        // Verify RS store has the sample
        let sample = rs_store.get_sample(&tracked, m0);
        assert!(sample.is_some());
        assert!(sample.unwrap().value.is_some());
    }

    #[test]
    fn benchmark_update_updates_all_affected() {
        let (cache, coordinator, mut rs_store) = setup();
        let benchmark = Symbol::parse("QQQ").unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        let outcomes = coordinator.on_benchmark_bar(&cache, &mut rs_store, &benchmark, m0);
        // Both AAPL and SPY track QQQ
        assert_eq!(outcomes.len(), 2);
        assert!(rs_store
            .get_sample(&Symbol::parse("AAPL").unwrap(), m0)
            .is_some());
        assert!(rs_store
            .get_sample(&Symbol::parse("SPY").unwrap(), m0)
            .is_some());
    }

    #[test]
    fn multi_symbol_tracked_independently() {
        let (cache, coordinator, mut rs_store) = setup();
        let aapl = Symbol::parse("AAPL").unwrap();
        let spy = Symbol::parse("SPY").unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        coordinator.on_tracked_bar(&cache, &mut rs_store, &aapl, m0);
        coordinator.on_tracked_bar(&cache, &mut rs_store, &spy, m0);

        assert_eq!(rs_store.len(), 2);

        let aapl_sample = rs_store.get_sample(&aapl, m0).unwrap();
        let spy_sample = rs_store.get_sample(&spy, m0).unwrap();
        assert!(aapl_sample.value.is_some());
        assert!(spy_sample.value.is_some());
    }

    #[test]
    fn unknown_tracked_returns_none() {
        let (cache, coordinator, mut rs_store) = setup();
        let unknown = Symbol::parse("UNKNOWN").unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        let outcome = coordinator.on_tracked_bar(&cache, &mut rs_store, &unknown, m0);
        assert!(outcome.is_none());
    }

    #[test]
    fn benchmark_remap_updates_on_next_bar() {
        let (cache, mut coordinator, mut rs_store) = setup();
        let aapl = Symbol::parse("AAPL").unwrap();
        let spy = Symbol::parse("SPY").unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        // Change AAPL 's benchmark to SPY
        coordinator.set_benchmark(aapl.clone(), spy.clone());

        let outcome = coordinator.on_tracked_bar(&cache, &mut rs_store, &aapl, m0);
        assert!(outcome.is_some());

        // Verify it used SPY as benchmark (different RS value than QQQ)
        let sample = rs_store.get_sample(&aapl, m0).unwrap();
        assert_eq!(sample.benchmark.as_str(), "SPY");
    }

    #[test]
    fn deterministic_outcome() {
        let (cache, coordinator, mut rs_store1) = setup();
        let aapl = Symbol::parse("AAPL").unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        coordinator.on_tracked_bar(&cache, &mut rs_store1, &aapl, m0);

        let mut rs_store2 = RSStore::new();
        let coordinator2 = {
            let mut c = RSRuntimeCoordinator::new();
            c.set_benchmark(
                Symbol::parse("AAPL").unwrap(),
                Symbol::parse("QQQ").unwrap(),
            );
            c
        };
        coordinator2.on_tracked_bar(&cache, &mut rs_store2, &aapl, m0);

        let s1 = rs_store1.get_sample(&aapl, m0).unwrap();
        let s2 = rs_store2.get_sample(&aapl, m0).unwrap();
        assert_eq!(s1.value, s2.value);
    }
}
