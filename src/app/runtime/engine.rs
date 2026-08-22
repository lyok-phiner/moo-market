//! RS-ARCH-004 — Private RsEngine
//!
//! Owns all mutable RS domain state. Runtime delegates to this engine.
//! No external mutation of engine internals.

use moo_domain::{
    calculate_cumulative_rs1m, calculate_cumulative_rs1m_append, DaySeries, MinuteIndex,
    OneMinuteBar, RS1mSample, RS1mSampleQuality, SampleSourceKind, SessionCache, Symbol,
};

use crate::app::runtime::{
    minutebar_product::MinuteBarProductMirror, rs1m_product_shadow::Rs1mProductShadowEngine,
    rs_health::RSLiveDiagnostics,
};
use crate::bar_aggregator::BarAggregator;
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
#[derive(Debug, Clone, Copy)]
pub(crate) struct CumulativePairState {
    pub(crate) anchor_tracked_close: f64,
    pub(crate) anchor_benchmark_close: f64,
    pub(crate) last_minute: MinuteIndex,
    pub(crate) last_tracked_close: f64,
    pub(crate) last_benchmark_close: f64,
    pub(crate) last_value: f64,
}

pub(crate) struct RuntimeUndoSnapshot {
    tracked_symbols: Vec<(Symbol, Symbol)>,
    benchmark_symbols: std::collections::BTreeSet<Symbol>,
    benchmark_ownership: std::collections::BTreeMap<Symbol, usize>,
    cumulative_states: std::collections::BTreeMap<(Symbol, Symbol), CumulativePairState>,
    pair_states: std::collections::BTreeMap<(Symbol, Symbol, MinuteIndex), PairState>,
    store: (
        std::collections::HashMap<Symbol, DaySeries<RS1mSample>>,
        u64,
        std::collections::HashMap<Symbol, u64>,
    ),
}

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
    /// Reference-aware ownership count for each active benchmark dependency.
    pub benchmark_ownership: std::collections::BTreeMap<Symbol, usize>,
    pub cumulative_states: std::collections::BTreeMap<(Symbol, Symbol), CumulativePairState>,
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
            benchmark_ownership: std::collections::BTreeMap::new(),
            cumulative_states: std::collections::BTreeMap::new(),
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
        *self
            .benchmark_ownership
            .entry(benchmark.clone())
            .or_default() += 1;
        self.tracked_symbols.push((tracked, benchmark));
        Ok(())
    }

    pub(crate) fn rebind_tracked_symbol(
        &mut self,
        tracked: &Symbol,
        benchmark: Symbol,
    ) -> Option<Symbol> {
        let entry = self
            .tracked_symbols
            .iter_mut()
            .find(|(symbol, _)| symbol == tracked)?;
        let old = entry.1.clone();
        if old == benchmark {
            return Some(old);
        }
        entry.1 = benchmark.clone();
        if old != benchmark {
            if let Some(count) = self.benchmark_ownership.get_mut(&old) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    self.benchmark_ownership.remove(&old);
                }
            }
            *self
                .benchmark_ownership
                .entry(benchmark.clone())
                .or_default() += 1;
        }
        self.benchmark_symbols = self.benchmark_ownership.keys().cloned().collect();
        self.cumulative_states
            .remove(&(tracked.clone(), old.clone()));
        self.pair_states
            .retain(|(symbol, pair_benchmark, _), _| symbol != tracked || pair_benchmark != &old);
        Some(old)
    }

    pub(crate) fn benchmark_ownership(&self, benchmark: &Symbol) -> usize {
        self.benchmark_ownership
            .get(benchmark)
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn transaction_snapshot(&self, tracked: &Symbol) -> Option<RuntimeUndoSnapshot> {
        let _ = tracked;
        Some(RuntimeUndoSnapshot {
            tracked_symbols: self.tracked_symbols.clone(),
            benchmark_symbols: self.benchmark_symbols.clone(),
            benchmark_ownership: self.benchmark_ownership.clone(),
            cumulative_states: self.cumulative_states.clone(),
            pair_states: self.pair_states.clone(),
            store: self.rs_store.transaction_snapshot(),
        })
    }

    pub(crate) fn restore_transaction_snapshot(&mut self, snapshot: RuntimeUndoSnapshot) {
        self.tracked_symbols = snapshot.tracked_symbols;
        self.benchmark_symbols = snapshot.benchmark_symbols;
        self.benchmark_ownership = snapshot.benchmark_ownership;
        self.cumulative_states = snapshot.cumulative_states;
        self.pair_states = snapshot.pair_states;
        self.rs_store.restore_transaction_snapshot(snapshot.store);
    }

    /// Exact benchmark classification by canonical identity.
    pub(crate) fn is_benchmark(&self, symbol: &Symbol) -> bool {
        self.benchmark_symbols.contains(symbol)
    }

    /// Unique canonical benchmark symbols, sorted (BTreeSet order).
    pub(crate) fn required_benchmark_symbols(&self) -> Vec<Symbol> {
        self.benchmark_symbols.iter().cloned().collect()
    }

    /// Compute and commit one cumulative session-relative sample for a matched
    /// live minute. The anchors and previous matched closes make the normal
    /// path O(1); the correction/initialization path is handled by
    /// `rebuild_cumulative_pair` before this method is called.
    pub(crate) fn compute_pair_and_store(
        &mut self,
        health: &mut RSLiveDiagnostics,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute_idx: MinuteIndex,
        source_kind: SampleSourceKind,
        recomputed: bool,
    ) -> RS1mSample {
        let (tracked_bar, benchmark_bar) = self
            .session_cache
            .as_ref()
            .and_then(|cache| {
                Some((
                    cache.bar(tracked, minute_idx)?.clone(),
                    cache.bar(benchmark, minute_idx)?.clone(),
                ))
            })
            .expect("matched bars must exist before cumulative RS computation");
        let key = (tracked.clone(), benchmark.clone());
        let (sample, next_state) = if let Some(state) = self.cumulative_states.get(&key).copied() {
            let sample = if minute_idx > state.last_minute {
                calculate_cumulative_rs1m_append(
                    &tracked_bar,
                    &benchmark_bar,
                    state.anchor_tracked_close,
                    state.anchor_benchmark_close,
                    state.last_tracked_close,
                    state.last_benchmark_close,
                    state.last_value,
                )
            } else {
                calculate_cumulative_rs1m(
                    &tracked_bar,
                    &benchmark_bar,
                    state.anchor_tracked_close,
                    state.anchor_benchmark_close,
                )
            }
            .expect("validated bars must produce cumulative RS");
            let next_state = CumulativePairState {
                last_minute: minute_idx,
                last_tracked_close: tracked_bar.close,
                last_benchmark_close: benchmark_bar.close,
                last_value: sample.value.expect("valid cumulative RS").as_decimal(),
                ..state
            };
            (sample, next_state)
        } else {
            let sample = calculate_cumulative_rs1m(
                &tracked_bar,
                &benchmark_bar,
                tracked_bar.close,
                benchmark_bar.close,
            )
            .expect("anchor bars must produce cumulative RS");
            let next_state = CumulativePairState {
                anchor_tracked_close: tracked_bar.close,
                anchor_benchmark_close: benchmark_bar.close,
                last_minute: minute_idx,
                last_tracked_close: tracked_bar.close,
                last_benchmark_close: benchmark_bar.close,
                last_value: sample.value.expect("valid cumulative RS").as_decimal(),
            };
            (sample, next_state)
        };
        self.cumulative_states.insert(key, next_state);
        health.tracked_bars_total += 1;
        health.benchmark_bars_total += 1;
        health.matched_pairs_total += 1;
        health.samples_attempted_total += 1;
        *health
            .samples_by_status
            .entry(format!("{:?}", sample.status))
            .or_insert(0) += 1;
        health.samples_valid_total += 1;
        let had_previous = self.rs_store.get_sample(tracked, minute_idx).is_some();
        let mut sample = sample;
        sample.quality = RS1mSampleQuality {
            source_kind,
            recomputed,
            replaced_previous: had_previous,
        };
        self.rs_store
            .insert_sample(tracked.clone(), minute_idx, sample.clone());
        if matches!(source_kind, SampleSourceKind::Correction) {
            health.samples_from_correction_total += 1;
        }
        if had_previous {
            health.samples_replaced_previous_total += 1;
        }
        sample
    }

    fn aligned_pair_bars(
        &self,
        tracked: &Symbol,
        benchmark: &Symbol,
    ) -> Vec<(MinuteIndex, OneMinuteBar, OneMinuteBar)> {
        let Some(cache) = self.session_cache.as_ref() else {
            return Vec::new();
        };
        (0..moo_domain::REGULAR_SESSION_MINUTES as u16)
            .filter_map(|raw| {
                let minute = MinuteIndex::try_new(raw).ok()?;
                Some((
                    minute,
                    cache.bar(tracked, minute)?.clone(),
                    cache.bar(benchmark, minute)?.clone(),
                ))
            })
            .collect()
    }

    /// Rebuild one tracked/benchmark cumulative series atomically. This is
    /// used only for initial state recovery or an explicit correction.
    pub(crate) fn rebuild_cumulative_pair(
        &mut self,
        health: &mut RSLiveDiagnostics,
        tracked: &Symbol,
        benchmark: &Symbol,
        source_kind: SampleSourceKind,
        recomputed: bool,
    ) -> Vec<(MinuteIndex, RS1mSample)> {
        let pairs = self.aligned_pair_bars(tracked, benchmark);
        let Some((_, anchor_tracked, anchor_benchmark)) = pairs.first().cloned() else {
            self.cumulative_states
                .remove(&(tracked.clone(), benchmark.clone()));
            return Vec::new();
        };
        // GOV-002 fix: capture which minutes already had stored samples so the
        // rebuild path reports `replaced_previous` (and the Correction counters)
        // exactly like the single-sample store path.
        let previous_minutes: std::collections::HashSet<u16> = self
            .rs_store
            .series(tracked)
            .map(|series| series.iter_present().map(|(idx, _)| idx.value()).collect())
            .unwrap_or_default();
        let mut samples = Vec::with_capacity(pairs.len());
        for (minute, tracked_bar, benchmark_bar) in &pairs {
            let mut sample = calculate_cumulative_rs1m(
                tracked_bar,
                benchmark_bar,
                anchor_tracked.close,
                anchor_benchmark.close,
            )
            .expect("aligned valid bars must produce cumulative RS");
            sample.quality = RS1mSampleQuality {
                source_kind,
                recomputed,
                replaced_previous: previous_minutes.contains(&minute.value()),
            };
            samples.push((*minute, sample));
        }
        let last = samples.last().expect("anchor creates one sample");
        let (_, last_tracked, last_benchmark) = pairs.last().expect("anchor creates one pair");
        self.cumulative_states.insert(
            (tracked.clone(), benchmark.clone()),
            CumulativePairState {
                anchor_tracked_close: anchor_tracked.close,
                anchor_benchmark_close: anchor_benchmark.close,
                last_minute: last.0,
                last_tracked_close: last_tracked.close,
                last_benchmark_close: last_benchmark.close,
                last_value: last.1.value.expect("valid cumulative RS").as_decimal(),
            },
        );
        self.rs_store
            .replace_series(tracked.clone(), samples.clone());
        for (minute, _) in &samples {
            self.pair_states.insert(
                (tracked.clone(), benchmark.clone(), *minute),
                PairState::Computed,
            );
        }
        let count = samples.len() as u64;
        health.tracked_bars_total = health.tracked_bars_total.saturating_add(count);
        health.benchmark_bars_total = health.benchmark_bars_total.saturating_add(count);
        health.matched_pairs_total = health.matched_pairs_total.saturating_add(count);
        health.samples_attempted_total = health.samples_attempted_total.saturating_add(count);
        health.samples_valid_total = health.samples_valid_total.saturating_add(count);
        health.rs_batch_points_computed = health.rs_batch_points_computed.saturating_add(count);
        // GOV-002 fix: keep the Correction / replaced-previous observability
        // counters consistent with the single-sample store path.
        // GOV-002/R11: the rebuild path is also a Product-shadow comparison
        // point — every rebuilt minute compares against canonical Product
        // envelopes exactly like the incremental compute path.
        if let Some(cache) = self.session_cache.as_ref() {
            for (minute, sample) in &samples {
                if let (Some(tracked_bar), Some(benchmark_bar)) =
                    (cache.bar(tracked, *minute), cache.bar(benchmark, *minute))
                {
                    let tracked_product = self.minutebar_product.current_product(
                        tracked,
                        &tracked_bar.session_id,
                        tracked_bar.minute_ts,
                    );
                    let benchmark_product = self.minutebar_product.current_product(
                        benchmark,
                        &benchmark_bar.session_id,
                        benchmark_bar.minute_ts,
                    );
                    self.rs1m_product_shadow.compare(
                        tracked_product,
                        benchmark_product,
                        sample,
                        &tracked_bar.session_id.clone(),
                    );
                }
            }
        }
        let replaced_count = samples
            .iter()
            .filter(|(minute, _)| previous_minutes.contains(&minute.value()))
            .count() as u64;
        if matches!(source_kind, SampleSourceKind::Correction) {
            health.samples_from_correction_total = health
                .samples_from_correction_total
                .saturating_add(replaced_count);
        }
        health.samples_replaced_previous_total = health
            .samples_replaced_previous_total
            .saturating_add(replaced_count);
        samples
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
        let pairs = self.aligned_pair_bars(tracked, benchmark);
        let Some((_, anchor_tracked, anchor_benchmark)) = pairs.first().cloned() else {
            return Vec::new();
        };
        let pair_by_minute: std::collections::BTreeMap<_, _> = pairs
            .into_iter()
            .map(|(minute, tracked_bar, benchmark_bar)| (minute, (tracked_bar, benchmark_bar)))
            .collect();
        let mut samples = Vec::with_capacity(minutes.len());
        for minute_idx in minutes.iter().copied() {
            let key = (tracked.clone(), benchmark.clone(), minute_idx);
            if self.pair_states.get(&key) == Some(&PairState::Computed) {
                continue;
            }
            let Some((tracked_bar, benchmark_bar)) = pair_by_minute.get(&minute_idx) else {
                self.pair_states.insert(key, PairState::WaitingBoth);
                continue;
            };
            health.tracked_bars_total += 1;
            health.benchmark_bars_total += 1;
            health.matched_pairs_total += 1;
            health.samples_attempted_total += 1;
            health.rs_batch_points_computed += 1;
            let mut sample = calculate_cumulative_rs1m(
                tracked_bar,
                benchmark_bar,
                anchor_tracked.close,
                anchor_benchmark.close,
            )
            .expect("aligned historical bars must produce cumulative RS");
            sample.quality = RS1mSampleQuality {
                source_kind: SampleSourceKind::HistoricalReconstruction,
                recomputed: false,
                replaced_previous: self.rs_store.get_sample(tracked, minute_idx).is_some(),
            };
            health.samples_valid_total += 1;
            self.pair_states.insert(key, PairState::Computed);
            samples.push((minute_idx, sample));
        }
        if let Some((last_minute, last_sample)) = samples.last() {
            if let Some((last_tracked, last_benchmark)) = pair_by_minute.get(last_minute) {
                self.cumulative_states.insert(
                    (tracked.clone(), benchmark.clone()),
                    CumulativePairState {
                        anchor_tracked_close: anchor_tracked.close,
                        anchor_benchmark_close: anchor_benchmark.close,
                        last_minute: *last_minute,
                        last_tracked_close: last_tracked.close,
                        last_benchmark_close: last_benchmark.close,
                        last_value: last_sample.value.expect("valid cumulative RS").as_decimal(),
                    },
                );
            }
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
        let cumulative_key = (tracked.clone(), benchmark.clone());
        let needs_rebuild = allow_recompute
            || self
                .cumulative_states
                .get(&cumulative_key)
                .is_none_or(|state| minute_idx <= state.last_minute);
        if needs_rebuild {
            let rebuilt = self.rebuild_cumulative_pair(
                health,
                tracked,
                benchmark,
                source_kind,
                allow_recompute,
            );
            return rebuilt
                .into_iter()
                .find(|(minute, _)| *minute == minute_idx)
                .map(|(_, sample)| sample);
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

    pub(crate) fn install_prepared_cumulative_state(
        &mut self,
        tracked: &Symbol,
        benchmark: &Symbol,
        state: crate::app::runtime::rs_hydration_batch::PreparedCumulativeState,
    ) {
        self.cumulative_states.insert(
            (tracked.clone(), benchmark.clone()),
            CumulativePairState {
                anchor_tracked_close: state.anchor_tracked_close,
                anchor_benchmark_close: state.anchor_benchmark_close,
                last_minute: state.last_minute,
                last_tracked_close: state.last_tracked_close,
                last_benchmark_close: state.last_benchmark_close,
                last_value: state.last_value,
            },
        );
    }

    pub(crate) fn install_cumulative_state_from_series(
        &mut self,
        tracked: &Symbol,
        benchmark: &Symbol,
        tracked_bars: &[OneMinuteBar],
        benchmark_bars: &[OneMinuteBar],
        samples: &[(MinuteIndex, RS1mSample)],
    ) {
        let Some(session) = self.session_cache.as_ref().map(|cache| cache.session_id()) else {
            return;
        };
        let Some((first_minute, _)) = samples.first() else {
            return;
        };
        let Some((last_minute, last_sample)) = samples.last() else {
            return;
        };
        let tracked_by_minute: std::collections::BTreeMap<_, _> = tracked_bars
            .iter()
            .filter_map(|bar| {
                Some((
                    MinuteIndex::from_session_timestamp(session, bar.minute_ts).ok()?,
                    bar,
                ))
            })
            .collect();
        let benchmark_by_minute: std::collections::BTreeMap<_, _> = benchmark_bars
            .iter()
            .filter_map(|bar| {
                Some((
                    MinuteIndex::from_session_timestamp(session, bar.minute_ts).ok()?,
                    bar,
                ))
            })
            .collect();
        let Some(first_tracked) = tracked_by_minute.get(first_minute) else {
            return;
        };
        let Some(first_benchmark) = benchmark_by_minute.get(first_minute) else {
            return;
        };
        let Some(last_tracked) = tracked_by_minute.get(last_minute) else {
            return;
        };
        let Some(last_benchmark) = benchmark_by_minute.get(last_minute) else {
            return;
        };
        self.cumulative_states.insert(
            (tracked.clone(), benchmark.clone()),
            CumulativePairState {
                anchor_tracked_close: first_tracked.close,
                anchor_benchmark_close: first_benchmark.close,
                last_minute: *last_minute,
                last_tracked_close: last_tracked.close,
                last_benchmark_close: last_benchmark.close,
                last_value: last_sample.value.expect("valid cumulative RS").as_decimal(),
            },
        );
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
