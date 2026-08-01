//! RS-ARCH-004 — Private RsEngine
//!
//! Owns all mutable RS domain state. Runtime delegates to this engine.
//! No external mutation of engine internals.

use moo_domain::{MinuteIndex, RS1mSample, RS1mSampleStatus, SessionCache, Symbol};

use crate::app::runtime::rs_health::RSLiveDiagnostics;
use crate::bar_aggregator::BarAggregator;
use crate::rs_pipeline::IncrementalRSUpdatePipeline;
use crate::rs_store::RSStore;

/// Private RS engine. Owns all mutable RS domain objects.
pub(crate) struct RsEngine {
    pub session_cache: Option<SessionCache>,
    pub aggregator: Option<BarAggregator>,
    pub rs_store: RSStore,
    pub tracked_symbols: Vec<(Symbol, Symbol)>,
    /// Canonical benchmark symbols registered by any tracked symbol (unique).
    /// Used for exact benchmark event classification.
    pub benchmark_symbols: std::collections::BTreeSet<Symbol>,
    pub incremental_pipeline: IncrementalRSUpdatePipeline,
    /// Typed canonical pair keys: (tracked, benchmark, minute).
    pub computed_pairs: std::collections::BTreeSet<(Symbol, Symbol, MinuteIndex)>,
}

impl RsEngine {
    pub(crate) fn new() -> Self {
        Self {
            session_cache: None,
            aggregator: None,
            rs_store: RSStore::new(),
            tracked_symbols: Vec::new(),
            benchmark_symbols: std::collections::BTreeSet::new(),
            incremental_pipeline: IncrementalRSUpdatePipeline,
            computed_pairs: std::collections::BTreeSet::new(),
        }
    }

    /// Register a tracked/benchmark pair and maintain the benchmark set.
    /// Rejects bare (non-market-qualified) symbols at the runtime boundary.
    pub(crate) fn add_tracked_symbol(
        &mut self,
        tracked: Symbol,
        benchmark: Symbol,
    ) -> Result<(), moo_domain::DomainError> {
        if !tracked.is_qualified() {
            return Err(moo_domain::DomainError::SymbolNotCanonical {
                value: tracked.as_str().to_string(),
            });
        }
        if !benchmark.is_qualified() {
            return Err(moo_domain::DomainError::SymbolNotCanonical {
                value: benchmark.as_str().to_string(),
            });
        }
        self.benchmark_symbols.insert(benchmark.clone());
        self.tracked_symbols.push((tracked, benchmark));
        Ok(())
    }

    /// Exact benchmark classification by canonical identity.
    pub(crate) fn is_benchmark(&self, symbol: &Symbol) -> bool {
        self.benchmark_symbols.contains(symbol)
    }

    /// Unique canonical benchmark symbols, sorted (BTreeSet order).
    pub(crate) fn required_benchmark_symbols(&self) -> Vec<Symbol> {
        self.benchmark_symbols.iter().cloned().collect()
    }

    /// Compute one RS1m sample for a pair whose bars are both present, record
    /// diagnostics, and commit it to RSStore. Returns the committed sample.
    pub(crate) fn compute_pair_and_store(
        &mut self,
        health: &mut RSLiveDiagnostics,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute_idx: MinuteIndex,
    ) -> RS1mSample {
        let cache = self
            .session_cache
            .as_mut()
            .expect("session active when computing a pair");
        health.tracked_bars_total += 1;
        health.benchmark_bars_total += 1;
        health.matched_pairs_total += 1;
        health.samples_attempted_total += 1;
        let result = self
            .incremental_pipeline
            .update_minute(cache, tracked, benchmark, minute_idx);
        let status_str = format!("{:?}", result.sample.status);
        *health.samples_by_status.entry(status_str).or_insert(0) += 1;
        if matches!(result.sample.status, RS1mSampleStatus::Valid) {
            health.samples_valid_total += 1;
        }
        self.rs_store
            .insert_sample(tracked.clone(), minute_idx, result.sample.clone());
        result.sample
    }
}
