//! RS-ARCH-004 — Private RsEngine
//!
//! Owns all mutable RS domain state. Runtime delegates to this engine.
//! No external mutation of engine internals.

use moo_domain::{
    MinuteIndex, RS1mSample, RS1mSampleQuality, RS1mSampleStatus, SampleSourceKind, SessionCache,
    Symbol,
};

use crate::app::runtime::{
    minutebar_product::MinuteBarProductMirror, rs1m_product_shadow::Rs1mProductShadowEngine,
    rs_health::RSLiveDiagnostics,
};
use crate::bar_aggregator::BarAggregator;
use crate::rs_pipeline::IncrementalRSUpdatePipeline;
use crate::rs_store::RSStore;

/// State of one (tracked, benchmark, minute) pair in the current session.
///
/// The state machine makes RS1m computation independent of event arrival
/// order: whichever side's completed bar arrives first, the pair waits in a
/// `Waiting*` state until both bars exist, then becomes `Computed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PairState {
    /// Neither side has a completed bar for the minute yet.
    WaitingBoth,
    /// Benchmark bar present, tracked bar missing.
    WaitingTracked,
    /// Tracked bar present, benchmark bar missing.
    WaitingBenchmark,
    /// Sample computed and stored.
    Computed,
}

/// Private RS engine. Owns all mutable RS domain objects.
pub(crate) struct RsEngine {
    pub session_cache: Option<SessionCache>,
    /// R10 Product mirror; SessionCache remains the authoritative source.
    pub minutebar_product: MinuteBarProductMirror,
    /// R11 Product-only observer; legacy RSStore remains authoritative.
    pub rs1m_product_shadow: Rs1mProductShadowEngine,
    pub aggregator: Option<BarAggregator>,
    pub rs_store: RSStore,
    pub tracked_symbols: Vec<(Symbol, Symbol)>,
    /// Canonical benchmark symbols registered by any tracked symbol (unique).
    /// Used for exact benchmark event classification.
    pub benchmark_symbols: std::collections::BTreeSet<Symbol>,
    pub incremental_pipeline: IncrementalRSUpdatePipeline,
    /// Typed pair state per (tracked, benchmark, minute).
    pub pair_states: std::collections::BTreeMap<(Symbol, Symbol, MinuteIndex), PairState>,
}

impl RsEngine {
    pub(crate) fn new() -> Self {
        Self {
            session_cache: None,
            minutebar_product: MinuteBarProductMirror::default(),
            rs1m_product_shadow: Rs1mProductShadowEngine::default(),
            aggregator: None,
            rs_store: RSStore::new(),
            tracked_symbols: Vec::new(),
            benchmark_symbols: std::collections::BTreeSet::new(),
            incremental_pipeline: IncrementalRSUpdatePipeline,
            pair_states: std::collections::BTreeMap::new(),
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
    /// diagnostics, stamp quality metadata, and commit it to RSStore.
    /// Returns the committed sample.
    pub(crate) fn compute_pair_and_store(
        &mut self,
        health: &mut RSLiveDiagnostics,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute_idx: MinuteIndex,
        source_kind: SampleSourceKind,
        recomputed: bool,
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
        } else {
            health.samples_invalid_status_total += 1;
        }
        let mut sample = result.sample;
        let had_previous = self.rs_store.get_sample(tracked, minute_idx).is_some();
        sample.quality = RS1mSampleQuality {
            source_kind,
            recomputed,
            replaced_previous: had_previous,
        };
        self.rs_store
            .insert_sample(tracked.clone(), minute_idx, sample.clone());
        crate::app::runtime::rs_trace::trace(
            "sample_stored",
            &[
                ("tracked", tracked.as_str().to_string()),
                ("minute", format!("{}", minute_idx.value())),
                ("status", format!("{:?}", sample.status)),
                ("revision", self.rs_store.revision().to_string()),
            ],
        );
        match source_kind {
            SampleSourceKind::Correction => health.samples_from_correction_total += 1,
            SampleSourceKind::LiveRollover
            | SampleSourceKind::LateRecovery
            | SampleSourceKind::HistoricalReconstruction
            | SampleSourceKind::Batch => {}
        }
        if sample.quality.replaced_previous {
            health.samples_replaced_previous_total += 1;
        }
        sample
    }

    /// Reconcile one (tracked, benchmark, minute) pair against the session
    /// cache, computing and storing the sample as soon as both bars exist.
    ///
    /// Arrival-order independent: the pair is marked `Computed` only after a
    /// successful computation; otherwise it stays in a `Waiting*` state so a
    /// late bar can complete it later. With `allow_recompute == false` (the
    /// live rollover path) an already-`Computed` pair is skipped, which makes
    /// duplicate event delivery idempotent and protects a stored sample from
    /// being overwritten by late-rollover artifacts. The explicit corrected-bar
    /// path passes `allow_recompute == true`.
    /// BUGFIX-B07: batch-compute RS samples for a set of minutes WITHOUT
    /// touching the public store.  The runtime commits the returned samples
    /// atomically (one revision bump) after this pure computation returns.
    /// Already-Computed minutes are skipped (idempotent) and Waiting minutes
    /// keep their pair state.  No App mutation, public revision bump, channel
    /// event, or draw request happens inside this loop.
    pub(crate) fn compute_batch(
        &mut self,
        health: &mut RSLiveDiagnostics,
        tracked: &Symbol,
        benchmark: &Symbol,
        minutes: &std::collections::BTreeSet<MinuteIndex>,
    ) -> Vec<(MinuteIndex, RS1mSample)> {
        let mut samples = Vec::with_capacity(minutes.len());
        for minute_idx in minutes.iter().copied() {
            let key = (tracked.clone(), benchmark.clone(), minute_idx);
            if self.pair_states.get(&key) == Some(&PairState::Computed) {
                continue; // already computed by the live path; idempotent
            }
            let (has_track, has_bench) = self
                .session_cache
                .as_ref()
                .map(|cache| {
                    (
                        cache.bar(tracked, minute_idx).is_some(),
                        cache.bar(benchmark, minute_idx).is_some(),
                    )
                })
                .unwrap_or((false, false));
            if !(has_track && has_bench) {
                let state = match (has_track, has_bench) {
                    (true, false) => PairState::WaitingBenchmark,
                    (false, true) => PairState::WaitingTracked,
                    (false, false) => PairState::WaitingBoth,
                    (true, true) => unreachable!("both present handled above"),
                };
                self.pair_states.insert(key, state);
                continue;
            }
            health.tracked_bars_total += 1;
            health.benchmark_bars_total += 1;
            health.matched_pairs_total += 1;
            health.samples_attempted_total += 1;
            health.rs_batch_points_computed += 1;
            let cache = self
                .session_cache
                .as_mut()
                .expect("session active during batch compute");
            let result = self
                .incremental_pipeline
                .update_minute(cache, tracked, benchmark, minute_idx);
            let status_str = format!("{:?}", result.sample.status);
            *health.samples_by_status.entry(status_str).or_insert(0) += 1;
            if matches!(result.sample.status, RS1mSampleStatus::Valid) {
                health.samples_valid_total += 1;
            } else {
                health.samples_invalid_status_total += 1;
            }
            let mut sample = result.sample;
            let had_previous = self.rs_store.get_sample(tracked, minute_idx).is_some();
            sample.quality = RS1mSampleQuality {
                source_kind: SampleSourceKind::HistoricalReconstruction,
                recomputed: false,
                replaced_previous: had_previous,
            };
            self.pair_states.insert(key, PairState::Computed);
            samples.push((minute_idx, sample));
        }
        samples
    }

    pub(crate) fn reconcile_pair(
        &mut self,
        health: &mut RSLiveDiagnostics,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute_idx: MinuteIndex,
        source_kind: SampleSourceKind,
        allow_recompute: bool,
    ) -> Option<RS1mSample> {
        let key = (tracked.clone(), benchmark.clone(), minute_idx);
        if !allow_recompute && self.pair_states.get(&key) == Some(&PairState::Computed) {
            return None; // already computed and stored; idempotent
        }
        let (has_track, has_bench) = self
            .session_cache
            .as_ref()
            .map(|cache| {
                (
                    cache.bar(tracked, minute_idx).is_some(),
                    cache.bar(benchmark, minute_idx).is_some(),
                )
            })
            .unwrap_or((false, false));
        health.debug_bench_bucket_found = has_bench;
        health.debug_bench_same_minute = has_track;
        if !(has_track && has_bench) {
            let state = match (has_track, has_bench) {
                (true, false) => PairState::WaitingBenchmark,
                (false, true) => PairState::WaitingTracked,
                (false, false) => PairState::WaitingBoth,
                (true, true) => unreachable!("both present handled above"),
            };
            self.pair_states.insert(key, state);
            crate::app::runtime::rs_trace::trace(
                "pair_waiting",
                &[
                    ("tracked", tracked.as_str().to_string()),
                    ("benchmark", benchmark.as_str().to_string()),
                    ("minute", format!("{}", minute_idx.value())),
                    ("state", format!("{state:?}")),
                    ("has_track", has_track.to_string()),
                    ("has_bench", has_bench.to_string()),
                ],
            );
            return None;
        }
        crate::app::runtime::rs_trace::trace(
            "pair_compute",
            &[
                ("tracked", tracked.as_str().to_string()),
                ("benchmark", benchmark.as_str().to_string()),
                ("minute", format!("{}", minute_idx.value())),
                ("allow_recompute", allow_recompute.to_string()),
            ],
        );
        // With the symmetric state machine (000O.3), pair-level waiting is the
        // normal flow: whichever side arrives second computes. The live path is
        // therefore always LiveRollover; Correction is the explicit recompute
        // path; LateRecovery is reserved for future explicit late-event
        // handling (e.g. backward-timestamp hardening).
        let sample = self.compute_pair_and_store(
            health,
            tracked,
            benchmark,
            minute_idx,
            source_kind,
            allow_recompute,
        );
        // R11 runs strictly after legacy computation/store. Its inputs come
        // only from R10 canonical MinuteBar Product envelopes; `sample` is
        // comparison evidence and remains the returned authoritative result.
        let (tracked_product, benchmark_product, date) = self
            .session_cache
            .as_ref()
            .map(|cache| {
                let tracked_bar = cache
                    .bar(tracked, minute_idx)
                    .expect("pair checked present");
                let benchmark_bar = cache
                    .bar(benchmark, minute_idx)
                    .expect("pair checked present");
                (
                    self.minutebar_product.current_product(
                        tracked,
                        &tracked_bar.session_id,
                        tracked_bar.minute_ts,
                    ),
                    self.minutebar_product.current_product(
                        benchmark,
                        &benchmark_bar.session_id,
                        benchmark_bar.minute_ts,
                    ),
                    tracked_bar.session_id.clone(),
                )
            })
            .unwrap_or((None, None, String::new()));
        self.rs1m_product_shadow
            .compare(tracked_product, benchmark_product, &sample, &date);
        self.pair_states.insert(key, PairState::Computed);
        Some(sample)
    }

    /// Current state of a (tracked, benchmark, minute) pair, if tracked.
    pub(crate) fn pair_state(
        &self,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute_idx: MinuteIndex,
    ) -> Option<PairState> {
        self.pair_states
            .get(&(tracked.clone(), benchmark.clone(), minute_idx))
            .copied()
    }
}
