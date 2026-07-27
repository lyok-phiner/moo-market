//! RS-ARCH-004 — Private RsEngine
//!
//! Owns all mutable RS domain state. Runtime delegates to this engine.
//! No external mutation of engine internals.

use moo_domain::{MinuteIndex, OneMinuteBar, RS1mSample, SessionCache, SessionId, Symbol};

use crate::bar_aggregator::BarAggregator;
use crate::normalizer::NormalizedMarketEvent;
use crate::rs_pipeline::IncrementalRSUpdatePipeline;
use crate::rs_store::RSStore;
use crate::session_cache_ingestion::ingest_completed_bar;

/// Engine-owned RS diagnostics.
///
/// Fields are incremented by the engine during RS computation but
/// are not yet surfaced through the runtime query API. They remain
/// available for future diagnostics integration.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct EngineDiagnostics {
    pub samples_attempted_total: u64,
    pub samples_valid_total: u64,
    pub samples_by_status: std::collections::BTreeMap<String, u64>,
    pub tracked_bars_total: u64,
    pub benchmark_bars_total: u64,
    pub matched_pairs_total: u64,
}

impl EngineDiagnostics {
    pub(crate) fn new() -> Self {
        Self {
            samples_attempted_total: 0,
            samples_valid_total: 0,
            samples_by_status: std::collections::BTreeMap::new(),
            tracked_bars_total: 0,
            benchmark_bars_total: 0,
            matched_pairs_total: 0,
        }
    }
}

/// Private RS engine. Owns all mutable RS domain objects.
pub(crate) struct RsEngine {
    pub session_cache: Option<SessionCache>,
    pub aggregator: Option<BarAggregator>,
    pub rs_store: RSStore,
    pub tracked_symbols: Vec<(Symbol, Symbol)>,
    pub incremental_pipeline: IncrementalRSUpdatePipeline,
    pub computed_pairs: std::collections::BTreeSet<(String, String, u16)>,
    #[allow(dead_code)]
    pub diagnostics: EngineDiagnostics,
}

impl RsEngine {
    pub(crate) fn new() -> Self {
        Self {
            session_cache: None,
            aggregator: None,
            rs_store: RSStore::new(),
            tracked_symbols: Vec::new(),
            incremental_pipeline: IncrementalRSUpdatePipeline,
            computed_pairs: std::collections::BTreeSet::new(),
            diagnostics: EngineDiagnostics::new(),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn start_session(&mut self, session_id: SessionId) {
        self.session_cache = Some(SessionCache::new(session_id));
        self.aggregator = Some(BarAggregator::new(format!(
            "{:04}-{:02}-{:02}",
            session_id.market_date.year, session_id.market_date.month, session_id.market_date.day,
        )));
        self.rs_store.clear();
        self.computed_pairs.clear();
    }

    #[allow(dead_code)]
    pub(crate) fn is_session_active(&self) -> bool {
        self.session_cache.is_some()
    }

    #[allow(dead_code)]
    pub(crate) fn add_tracked_symbol(&mut self, tracked: Symbol, benchmark: Symbol) {
        self.tracked_symbols.push((tracked, benchmark));
    }

    /// Aggregate a normalized event. Returns the rollover if a minute boundary was crossed.
    #[allow(dead_code)]
    pub(crate) fn aggregate_event(
        &mut self,
        event: &NormalizedMarketEvent,
    ) -> Option<crate::bar_aggregator::RolloverOutcome> {
        self.aggregator.as_mut()?.ingest(event)
    }

    /// Ingest a completed bar into the session cache.
    #[allow(dead_code)]
    pub(crate) fn ingest_bar(&mut self, bar: OneMinuteBar) -> bool {
        if let Some(cache) = self.session_cache.as_mut() {
            ingest_completed_bar(cache, bar).is_ok()
        } else {
            false
        }
    }

    /// Check if a bar exists in the cache.
    #[allow(dead_code)]
    pub(crate) fn has_bar(&self, symbol: &Symbol, minute: MinuteIndex) -> bool {
        self.session_cache
            .as_ref()
            .and_then(|c| c.bar(symbol, minute))
            .is_some()
    }

    /// Compute RS for a tracked/benchmark pair at a given minute.
    #[allow(dead_code)]
    pub(crate) fn compute_rs(
        &mut self,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute: MinuteIndex,
    ) -> RS1mSample {
        if let Some(cache) = self.session_cache.as_mut() {
            let result = self
                .incremental_pipeline
                .update_minute(cache, tracked, benchmark, minute);
            let status = &result.sample.status;
            let status_str = format!("{status:?}");
            *self
                .diagnostics
                .samples_by_status
                .entry(status_str)
                .or_insert(0) += 1;
            self.diagnostics.samples_attempted_total += 1;
            if matches!(result.sample.status, moo_domain::RS1mSampleStatus::Valid) {
                self.diagnostics.samples_valid_total += 1;
            }
            self.rs_store
                .insert_sample(tracked.clone(), minute, result.sample.clone());
            result.sample
        } else {
            // No session cache — return an empty sample
            RS1mSample {
                symbol: tracked.clone(),
                benchmark: benchmark.clone(),
                minute_ts: moo_domain::UtcMillis::from_unix_millis(0),
                value: None,
                symbol_return: None,
                benchmark_return: None,
                status: moo_domain::RS1mSampleStatus::MissingBothBars,
            }
        }
    }

    /// Store sample count for health.
    #[allow(dead_code)]
    pub(crate) fn store_sample_count(&self) -> usize {
        self.rs_store.len()
    }

    /// RSStore symbol count.
    #[allow(dead_code)]
    pub(crate) fn store_symbol_count(&self) -> usize {
        self.rs_store.len()
    }
}
