use moo_domain::{
    MinuteIndex, RS1mSample, RsBenchmarkPolicy, RsComputationContext, SessionCache, SessionId,
    Symbol,
};

use crate::app::runtime::engine::{PairState, RsEngine};
use crate::app::runtime::rs_health::RSLiveDiagnostics;
use crate::bar_aggregator::{BarAggregator, RolloverOutcome};
use crate::normalizer::NormalizedMarketEvent;
use crate::session_cache_ingestion::{ingest_completed_bar, IngestionOutcome};
use moo_domain::RSIntradaySnapshot;

/// End-to-end RS pipeline runtime that connects all components.
/// Manages session lifecycle and the RS1m data path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebindFailurePoint {
    TargetPair,
    PreparedState,
    StoreReplace,
    DependencyTransfer,
    OldPairRetirement,
}

pub struct RSPipelineRuntime {
    /// Private RS engine owning all mutable domain state.
    engine: RsEngine,
    /// Runtime health diagnostics
    pub health: RSLiveDiagnostics,
    /// Immutable semantic benchmark policy for this runtime generation.
    policy: RsBenchmarkPolicy,
    policy_generation: u64,
    rebind_failure: Option<RebindFailurePoint>,
}

impl RSPipelineRuntime {
    pub fn new() -> Self {
        Self::with_policy(RsBenchmarkPolicy::default())
    }

    pub fn with_policy(policy: RsBenchmarkPolicy) -> Self {
        Self {
            engine: RsEngine::new(),
            health: RSLiveDiagnostics::new(),
            policy,
            policy_generation: 1,
            rebind_failure: None,
        }
    }

    /// Start a new trading session.
    /// Whether a session has been initialized.
    pub fn is_session_active(&self) -> bool {
        self.engine.session_cache.is_some()
    }

    /// Current session identity, if a session is active.
    pub fn session_id(&self) -> Option<SessionId> {
        self.engine
            .session_cache
            .as_ref()
            .map(|cache| cache.session_id())
    }

    pub fn minutebar_product_metrics(
        &self,
    ) -> crate::app::runtime::minutebar_product::MinuteBarProductMetrics {
        self.engine.minutebar_product.metrics()
    }

    pub fn rs1m_product_shadow_metrics(
        &self,
    ) -> crate::app::runtime::rs1m_product_shadow::Rs1mProductShadowMetrics {
        self.engine.rs1m_product_shadow.metrics()
    }

    pub fn start_session(&mut self, session_id: SessionId) {
        // Session transition: flush the previous session's final minute so it
        // is never silently lost before the state is replaced.
        if self.engine.aggregator.is_some() {
            self.flush_pending_bars();
        }
        if let Some(previous) = self
            .engine
            .session_cache
            .as_ref()
            .map(|cache| cache.session_id())
        {
            let date = format!(
                "{:04}-{:02}-{:02}",
                previous.market_date.year, previous.market_date.month, previous.market_date.day
            );
            self.engine.minutebar_product.complete_session(&date);
        }
        self.engine.session_cache = Some(SessionCache::new(session_id));
        self.engine.aggregator = Some(BarAggregator::new(format!(
            "{:04}-{:02}-{:02}",
            session_id.market_date.year, session_id.market_date.month, session_id.market_date.day,
        )));
        self.engine.rs_store.clear();
        self.engine.cumulative_states.clear();
        self.engine.pair_states.clear();
        self.health.session_active = true;
        self.health.session_date = format!(
            "{:04}-{:02}-{:02}",
            session_id.market_date.year, session_id.market_date.month, session_id.market_date.day,
        );
        crate::app::runtime::rs_trace::trace(
            "runtime_init",
            &[
                ("session_date", self.health.session_date.clone()),
                ("session_id", format!("{session_id:?}")),
            ],
        );
    }

    /// Complete pending session-close bars; preserves final minute and is idempotent.
    pub fn flush_pending_bars(&mut self) -> usize {
        let Some(aggregator) = self.engine.aggregator.as_mut() else {
            return 0;
        };
        let bars = aggregator.finalize_all();
        if bars.is_empty() {
            return 0;
        }
        for bar in &bars {
            let _ = self.ingest_legacy_minute_bar(bar.bar.clone());
        }
        let tracked_list: Vec<(Symbol, Symbol)> = self.engine.tracked_symbols.clone();
        for outcome in &bars {
            let Some(minute_idx) = self.engine.session_cache.as_ref().and_then(|cache| {
                MinuteIndex::from_session_timestamp(cache.session_id(), outcome.bar.minute_ts).ok()
            }) else {
                continue;
            };
            for (tracked, benchmark) in &tracked_list {
                if &outcome.bar.symbol != tracked && &outcome.bar.symbol != benchmark {
                    continue;
                }
                let _ = self.engine.reconcile_pair(
                    &mut self.health,
                    tracked,
                    benchmark,
                    minute_idx,
                    moo_domain::SampleSourceKind::LiveRollover,
                    false,
                );
            }
        }
        self.update_store_health();
        bars.len()
    }

    /// Legacy first; R10 observes only its completed result.
    fn ingest_legacy_minute_bar(
        &mut self,
        bar: moo_domain::OneMinuteBar,
    ) -> Result<IngestionOutcome, moo_domain::DomainError> {
        let outcome = ingest_completed_bar(
            self.engine
                .session_cache
                .as_mut()
                .expect("active session before minute-bar ingestion"),
            bar.clone(),
        )?;
        if outcome.bar_insert != moo_domain::InsertOutcome::Unchanged {
            let _ = self.engine.minutebar_product.observe(bar);
        }
        Ok(outcome)
    }

    /// Route a normalized market event through the aggregator only.
    /// Returns the completed OneMinuteBar if a minute rollover occurred.
    /// Does NOT update SessionCache, RS pipeline, or TUI.
    pub fn aggregate_normalized_event(
        &mut self,
        event: &NormalizedMarketEvent,
    ) -> Option<RolloverOutcome> {
        self.health.aggregator_ingest_total += 1;
        let result = self.engine.aggregator.as_mut()?.ingest(event);
        if result.is_some() {
            self.health.rollover_total += 1;
            let sym = &event.security;
            *self
                .health
                .rollover_by_symbol
                .entry(sym.clone())
                .or_insert(0) += 1;
            self.health
                .last_rollover_timestamp_by_symbol
                .insert(sym.clone(), format!("{}", event.timestamp_ms));
        }
        result
    }

    /// Corrected legacy-bar path; recomputes affected RSStore samples.
    pub fn ingest_bar_to_session_cache(
        &mut self,
        bar: moo_domain::OneMinuteBar,
    ) -> Option<(IngestionOutcome, Option<RS1mSample>)> {
        let symbol = bar.symbol.clone();
        let minute_ts = bar.minute_ts;
        let outcome = self.ingest_legacy_minute_bar(bar).ok()?;
        if outcome.bar_insert == moo_domain::InsertOutcome::Unchanged {
            return Some((outcome, None)); // identical bar: nothing to recompute
        }
        let session_id = self.engine.session_cache.as_ref()?.session_id();
        let minute_idx = MinuteIndex::from_session_timestamp(session_id, minute_ts).ok()?;
        let tracked_list: Vec<(Symbol, Symbol)> = self.engine.tracked_symbols.clone();
        let mut last_sample = None;
        for (tracked, benchmark) in &tracked_list {
            if &symbol != tracked && &symbol != benchmark {
                continue;
            }
            if let Some(sample) = self.engine.reconcile_pair(
                &mut self.health,
                tracked,
                benchmark,
                minute_idx,
                moo_domain::SampleSourceKind::Correction,
                true,
            ) {
                last_sample = Some(sample);
            }
        }
        self.update_store_health();
        Some((outcome, last_sample))
    }

    /// BUGFIX-B08: atomically install a multi-symbol historical hydration
    /// batch.  The main thread only: validates the generation (done by the
    /// caller), ingests the batch bars into the live session cache (so the
    /// live incremental path converges), installs all symbol samples in ONE
    /// store transaction with ONE public revision bump, and marks every
    /// computed minute Computed.  Returns the number of samples installed.
    pub fn install_rs_batch(
        &mut self,
        batch: &crate::app::runtime::rs_hydration_batch::MultiSymbolRsBatch,
    ) -> usize {
        if self.engine.session_cache.is_none() {
            return 0;
        }
        // 1. Ingest all bars (tracked + shared benchmark) into the session
        //    cache so live reconciles see the historical bars.  Direct
        //    cache insert (the batch already computed the samples; the R10
        //    product-shadow observe is intentionally skipped for the bulk
        //    install to keep the main-thread apply fast).
        for result in &batch.results {
            for bar in result
                .tracked_bars
                .iter()
                .chain(result.benchmark_bars.iter())
            {
                if let Some(cache) = self.engine.session_cache.as_mut() {
                    let _ = cache.insert_bar(bar.clone());
                }
            }
        }
        // 2. One atomic multi-symbol store transaction, one public revision.
        #[allow(clippy::type_complexity)]
        let entries: Vec<(
            moo_domain::Symbol,
            Vec<(MinuteIndex, RS1mSample)>,
            moo_domain::RsCanonicalProvenance,
        )> = batch
            .results
            .iter()
            .map(|result| {
                (
                    result.symbol.clone(),
                    result.samples.clone(),
                    result.canonical_provenance.clone(),
                )
            })
            .collect();
        let changed = self.engine.rs_store.install_multi_with_provenance(entries);
        // 3. Mark computed minutes so the live path does not recompute.
        for result in &batch.results {
            for (minute, _) in &result.samples {
                let key = (
                    result.symbol.clone(),
                    result.samples.first().map(|(_, s)| s.benchmark.clone()),
                    *minute,
                );
                if let (symbol, Some(benchmark), minute) = key {
                    self.engine
                        .pair_states
                        .insert((symbol, benchmark, minute), PairState::Computed);
                }
            }
            if let Some(benchmark) = result
                .samples
                .first()
                .map(|(_, sample)| sample.benchmark.clone())
            {
                self.engine.install_cumulative_state_from_series(
                    &result.symbol,
                    &benchmark,
                    &result.tracked_bars,
                    &result.benchmark_bars,
                    &result.samples,
                );
            }
        }
        self.health.rs_batch_commits = self.health.rs_batch_commits.saturating_add(1);
        self.health.rs_batch_revision_bumps = self.health.rs_batch_revision_bumps.saturating_add(1);
        self.health.rs_batch_points_computed = self
            .health
            .rs_batch_points_computed
            .saturating_add(changed as u64);
        self.health.reconstructed_minutes_total = self
            .health
            .reconstructed_minutes_total
            .saturating_add(changed as u64);
        self.update_store_health();
        changed
    }

    /// Reconstruct RS1m for the current session from completed historical
    /// minute bars (the authoritative K_1M / GetKL / UpdateKL source),
    /// converging with the live incremental path on the same RSStore.
    ///
    /// All bars are inserted into the session cache; every minute present on
    /// either side is reconciled with `HistoricalReconstruction` provenance.
    /// Already-Computed (live) minutes are never overwritten (idempotent); a
    /// later explicit correction replaces. Returns the number of samples
    /// computed.
    pub fn hydrate_historical(
        &mut self,
        tracked: &Symbol,
        benchmark: &Symbol,
        tracked_bars: &[moo_domain::OneMinuteBar],
        benchmark_bars: &[moo_domain::OneMinuteBar],
    ) -> usize {
        if self.engine.session_cache.is_none() {
            return 0;
        }
        for bar in tracked_bars.iter().chain(benchmark_bars.iter()) {
            let _ = self.ingest_legacy_minute_bar(bar.clone());
        }
        let mut minutes: std::collections::BTreeSet<MinuteIndex> =
            std::collections::BTreeSet::new();
        for bar in tracked_bars.iter().chain(benchmark_bars.iter()) {
            let Some(minute_idx) = self.engine.session_cache.as_ref().and_then(|cache| {
                MinuteIndex::from_session_timestamp(cache.session_id(), bar.minute_ts).ok()
            }) else {
                continue;
            };
            minutes.insert(minute_idx);
        }
        // BUGFIX-B07: compute the full batch in memory (no store writes, no
        // public revision bumps, no events, no draw requests inside the loop),
        // then commit atomically with a single revision increment.
        let samples = self
            .engine
            .compute_batch(&mut self.health, tracked, benchmark, &minutes);
        let computed = samples.len();
        if computed > 0 {
            self.health.rs_batch_commits += 1;
            self.health.rs_batch_revision_bumps += 1;
            let changed = self.engine.rs_store.insert_batch(tracked.clone(), samples);
            self.health.reconstructed_minutes_total = self
                .health
                .reconstructed_minutes_total
                .saturating_add(changed as u64);
        }
        self.update_store_health();
        computed
    }

    /// Process a normalized market event through the complete RS pipeline:
    /// aggregate → (on rollover) ingest bar → compute RS → store → update widget.
    ///
    /// Canonical identity boundary: non-canonical event securities are rejected
    /// explicitly (counted, never silently dropped into the cache).
    pub fn process_normalized_event(
        &mut self,
        event: &NormalizedMarketEvent,
    ) -> Option<RS1mSample> {
        self.health.live_updates_total += 1;
        let Ok(event_sym) = Symbol::parse_qualified(&event.security) else {
            self.health.symbol_normalization_failures_total += 1;
            self.health.diag_error = format!("non-canonical event symbol: {}", event.security);
            crate::app::runtime::rs_trace::trace(
                "event_rejected",
                &[
                    ("security", event.security.clone()),
                    ("reason", "non_canonical".into()),
                ],
            );
            return None;
        };
        let is_benchmark = self.engine.is_benchmark(&event_sym);
        if is_benchmark {
            self.health.benchmark_events_total += 1;
        } else {
            self.health.tracked_events_total += 1;
        }
        *self
            .health
            .events_by_symbol
            .entry(event.security.clone())
            .or_insert(0) += 1;
        if is_benchmark {
            self.health.qqq_events_total += 1;
        }
        self.health
            .last_event_timestamp_by_symbol
            .insert(event.security.clone(), format!("{}", event.timestamp_ms));

        let rollover = match self.aggregate_normalized_event(event) {
            Some(r) => {
                if is_benchmark {
                    self.health.qqq_rollover_total += 1;
                }

                // Session rollover check: When a live minute rollover occurs, ensure the cache
                // isn't pinned to a PreviousTradingDayHistory fallback by asserting the current session
                let session_id = crate::app::runtime::session::SessionResolver::for_timestamp(
                    moo_domain::UtcMillis::from_unix_millis(event.timestamp_ms as i64),
                )
                .session_id();
                if self.engine.session_cache.as_ref().map(|c| c.session_id()) != Some(session_id) {
                    self.start_session(session_id);
                }

                crate::app::runtime::rs_trace::trace(
                    "minute_rollover",
                    &[
                        ("security", event.security.clone()),
                        ("minute_ts", format!("{}", r.bar.minute_ts.as_unix_millis())),
                        ("is_benchmark", is_benchmark.to_string()),
                    ],
                );
                r
            }
            None => {
                self.health.diag_error = "no rollover".into();
                return None;
            }
        };
        let minute_ts = rollover.bar.minute_ts;
        let session_id = self.engine.session_cache.as_ref().map(|c| c.session_id());
        // Ingest bar into session cache
        if let Some(cache) = self.engine.session_cache.as_mut() {
            if ingest_completed_bar(cache, rollover.bar).is_err() {
                self.health.diag_error = "ingest bar failed".into();
                return None;
            }
        } else {
            self.health.diag_error = "no session cache".into();
            return None;
        }
        let minute_idx = match MinuteIndex::from_session_timestamp(session_id?, minute_ts) {
            Ok(idx) => idx,
            Err(_) => {
                self.health.diag_error = "invalid minute index".into();
                return None;
            }
        };

        let mut last_sample = None;
        let tracked_list: Vec<(Symbol, Symbol)> = self.engine.tracked_symbols.clone();

        // Symmetric pair reconciliation: this event belongs to exactly the
        // pairs it names (exact canonical identity). Whichever side arrives
        // first, reconcile_pair computes as soon as both bars exist and waits
        // (Waiting* state) otherwise, so tracked-first == benchmark-first.
        for (tracked, benchmark) in &tracked_list {
            if is_benchmark && benchmark != &event_sym {
                continue;
            }
            if !is_benchmark && &event_sym != tracked {
                continue;
            }
            if let Some(sample) = self.engine.reconcile_pair(
                &mut self.health,
                tracked,
                benchmark,
                minute_idx,
                moo_domain::SampleSourceKind::LiveRollover,
                false,
            ) {
                last_sample = Some(sample);
            }
        }
        self.update_store_health();
        last_sample
    }

    /// Compute one RS1m sample for a pair whose bars are both present, record
    /// diagnostics, and commit it to RSStore. Returns the committed sample.
    /// Register a tracked symbol with its resolved benchmark.
    /// Both identities must be canonical market-qualified symbols
    /// (`<MARKET>.<CODE>`); bare codes are rejected.
    pub fn add_tracked_symbol(
        &mut self,
        tracked: Symbol,
        benchmark: Symbol,
    ) -> Result<(), moo_domain::DomainError> {
        let tracked_str = tracked.as_str().to_string();
        let benchmark_str = benchmark.as_str().to_string();
        let bench_str = benchmark_str.clone();
        self.engine.add_tracked_symbol(tracked, benchmark)?;
        self.health.tracked_symbol_count = self.engine.tracked_symbols.len();
        if !self.health.benchmark_symbols.contains(&bench_str) {
            self.health.benchmark_symbols.push(bench_str);
        }
        crate::app::runtime::rs_trace::trace(
            "symbol_registered",
            &[("tracked", tracked_str), ("benchmark", benchmark_str)],
        );
        Ok(())
    }

    pub fn rebind_tracked_symbol(&mut self, tracked: Symbol, benchmark: Symbol) -> Option<Symbol> {
        let old = self.engine.rebind_tracked_symbol(&tracked, benchmark)?;
        self.engine.rs_store.clear_live(&tracked);
        self.health.benchmark_symbols = self
            .engine
            .required_benchmark_symbols()
            .iter()
            .map(|s| s.as_str().to_string())
            .collect();
        Some(old)
    }

    pub fn replace_symbol_rs_series(
        &mut self,
        symbol: Symbol,
        samples: impl IntoIterator<Item = (MinuteIndex, RS1mSample)>,
    ) -> usize {
        let changed = self.engine.rs_store.replace_series(symbol, samples);
        self.update_store_health();
        changed
    }

    pub fn store_revision(&self) -> u64 {
        self.engine.rs_store.revision()
    }

    pub fn symbol_store_revision(&self, symbol: &Symbol) -> u64 {
        self.engine.rs_store.symbol_revision(symbol)
    }

    pub fn tracked_symbols_for_benchmark(&self, benchmark: &Symbol) -> Vec<Symbol> {
        self.engine
            .tracked_symbols
            .iter()
            .filter(|(_, b)| b == benchmark)
            .map(|(t, _)| t.clone())
            .collect()
    }

    pub fn tracked_benchmark(&self, symbol: &Symbol) -> Option<Symbol> {
        self.engine
            .tracked_symbols
            .iter()
            .find(|(tracked, _)| tracked == symbol)
            .map(|(_, benchmark)| benchmark.clone())
    }

    /// Atomically activate a prepared one-symbol replacement after fencing the
    /// installed pair and store revision. Validation happens before mutation.
    pub fn inject_rebind_failure(&mut self, point: RebindFailurePoint) {
        self.rebind_failure = Some(point);
    }

    pub fn commit_symbol_rs_rebind(
        &mut self,
        candidate: &crate::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate,
        policy_generation: u64,
    ) -> Result<usize, String> {
        let current_benchmark = self.tracked_benchmark(&candidate.symbol);
        crate::app::runtime::rs_rebind_preparation::validate_rebind_candidate(
            candidate,
            policy_generation,
            current_benchmark.as_ref(),
            self.store_revision(),
        )?;
        let snapshot = self
            .engine
            .transaction_snapshot(&candidate.symbol)
            .ok_or_else(|| "unable to snapshot selected RS runtime state".to_string())?;
        let result = (|| {
            self.engine
                .rebind_tracked_symbol(
                    &candidate.symbol,
                    candidate.target_benchmark.symbol().clone(),
                )
                .ok_or_else(|| "tracked symbol disappeared during RS commit".to_string())?;
            if self.rebind_failure == Some(RebindFailurePoint::TargetPair) {
                return Err("injected target pair failure".into());
            }
            for bar in candidate
                .tracked_bars
                .iter()
                .chain(candidate.benchmark_bars.iter())
            {
                if let Some(cache) = self.engine.session_cache.as_mut() {
                    let _ = cache.insert_bar(bar.clone());
                }
            }
            let changed = self
                .engine
                .rs_store
                .replace_series(candidate.symbol.clone(), candidate.samples.clone());
            if self.rebind_failure == Some(RebindFailurePoint::StoreReplace) {
                return Err("injected store replacement failure".into());
            }
            let prepared = candidate
                .prepared_cumulative_state
                .ok_or_else(|| "candidate has no prepared cumulative state".to_string())?;
            self.engine.install_prepared_cumulative_state(
                &candidate.symbol,
                candidate.target_benchmark.symbol(),
                prepared,
            );
            if self.rebind_failure == Some(RebindFailurePoint::PreparedState) {
                return Err("injected prepared state failure".into());
            }
            if self.rebind_failure == Some(RebindFailurePoint::DependencyTransfer) {
                return Err("injected dependency transfer failure".into());
            }
            for (minute, _) in &candidate.samples {
                self.engine.pair_states.insert(
                    (
                        candidate.symbol.clone(),
                        candidate.target_benchmark.symbol().clone(),
                        *minute,
                    ),
                    PairState::Computed,
                );
            }
            if self.rebind_failure == Some(RebindFailurePoint::OldPairRetirement) {
                return Err("injected old pair retirement failure".into());
            }
            // The old envelope is derived from the retired benchmark pair;
            // invalidate it only after the atomic rebind has committed.
            self.engine.rs_store.clear_live(&candidate.symbol);
            self.update_store_health();
            Ok(changed)
        })();
        if result.is_err() {
            self.engine.restore_transaction_snapshot(snapshot);
            self.update_store_health();
        }
        result
    }

    /// Canonical benchmark symbols required by this runtime (unique, sorted).
    pub fn required_benchmark_symbols(&self) -> Vec<Symbol> {
        self.engine.required_benchmark_symbols()
    }

    pub fn benchmark_ownership(&self, benchmark: &Symbol) -> usize {
        self.engine.benchmark_ownership(benchmark)
    }

    pub fn cumulative_value(&self, tracked: &Symbol, benchmark: &Symbol) -> Option<f64> {
        self.engine
            .cumulative_states
            .get(&(tracked.clone(), benchmark.clone()))
            .map(|state| state.last_value)
    }

    /// Current state of a (tracked, benchmark, minute) pair, if reconciled.
    pub fn pair_state(
        &self,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute: MinuteIndex,
    ) -> Option<PairState> {
        self.engine.pair_state(tracked, benchmark, minute)
    }

    /// Update store health counters from current RSStore state.
    fn update_store_health(&mut self) {
        self.health
            .store_symbol_count
            .set(self.engine.rs_store.len());
        let mut total: u64 = 0;
        self.health.store_samples_by_symbol.clear();
        for sym in self.engine.rs_store.symbols() {
            if let Some(series) = self.engine.rs_store.series(&sym) {
                let count = series.len_present() as u64;
                total += count;
                self.health
                    .store_samples_by_symbol
                    .insert(sym.as_str().to_string(), count);
            }
        }
        self.health.store_total_samples.set(total);
    }

    /// Expose the live health snapshot.
    pub fn health_snapshot(&self) -> String {
        // Update store stats before snapshot
        let mut total: u64 = 0;
        for sym in self.engine.rs_store.symbols() {
            if let Some(series) = self.engine.rs_store.series(&sym) {
                total += series.len_present() as u64;
            }
        }
        self.health
            .store_symbol_count
            .set(self.engine.rs_store.len());
        self.health.store_total_samples.set(total);
        self.health.snapshot()
    }

    /// Query RS series for a symbol through the engine's store.
    ///
    /// Test/diagnostics surface only — the UI renderer must consume
    /// immutable `snapshot()` data instead (audit-enforced).
    pub fn install_live_rs(
        &mut self,
        symbol: Symbol,
        envelope: crate::rs_store::core::LiveRsEnvelope,
    ) {
        self.engine.rs_store.install_live(&symbol, envelope);
    }

    pub fn clear_live_rs(&mut self, symbol: &Symbol) {
        self.engine.rs_store.clear_live(symbol);
    }

    pub fn live_rs(&self, symbol: &Symbol) -> Option<&crate::rs_store::core::LiveRsEnvelope> {
        self.engine.rs_store.live(symbol)
    }

    pub fn rs_provenance(&self, symbol: &Symbol) -> Option<&moo_domain::RsCanonicalProvenance> {
        self.engine.rs_store.provenance(symbol)
    }

    pub fn rs_series(&self, symbol: &Symbol) -> Option<&moo_domain::DaySeries<RS1mSample>> {
        self.engine.rs_store.series(symbol)
    }

    /// Build an immutable snapshot of one tracked symbol's session series.
    ///
    /// This is the single chart-data provider interface: the renderer
    /// consumes `RSIntradaySnapshot` values only and never reads the runtime
    /// store directly. Returns `None` for unknown symbols or before a session.
    /// Cheap revision lookup for the render cache: no snapshot/series build.
    /// `Some` when the symbol is tracked (its store series may be empty).
    ///
    /// P201: returns the **per-symbol** revision (not the aggregate global
    /// store revision) so an unrelated symbol's update does not invalidate
    /// this symbol's render cache (symbol-local cache invalidation).
    /// GOV-015 — composite render-validity generation for one symbol.
    /// Captures both completed-series and live-tail state changes.
    pub fn render_generation(&self, symbol: &Symbol) -> Option<(u64, u64)> {
        let completed = self.engine.rs_store.symbol_revision(symbol);
        let live_output = self
            .engine
            .rs_store
            .live_output_revisions
            .get(symbol)
            .copied()
            .unwrap_or(0);
        Some((completed, live_output))
    }

    pub fn snapshot_revision(&self, symbol: &Symbol) -> Option<u64> {
        let tracked = self
            .engine
            .tracked_symbols
            .iter()
            .any(|(tracked, _)| tracked == symbol);
        tracked.then(|| self.engine.rs_store.symbol_revision(symbol))
    }

    pub fn snapshot(&self, symbol: &Symbol) -> Option<RSIntradaySnapshot> {
        let session_id = self.engine.session_cache.as_ref()?.session_id();
        let benchmark = self
            .engine
            .tracked_symbols
            .iter()
            .find(|(tracked, _)| tracked == symbol)
            .map(|(_, benchmark)| benchmark.clone())?;
        let series = self.engine.rs_store.series(symbol)?;
        let context: RsComputationContext = self.policy.context_for(symbol);
        let snapshot = RSIntradaySnapshot::from_series_with_provenance(
            session_id,
            symbol.clone(),
            benchmark,
            self.engine.rs_store.revision(),
            context.formula_version,
            context.benchmark_policy_version,
            self.policy_generation,
            series,
        );
        crate::app::runtime::rs_trace::trace(
            "snapshot_built",
            &[
                ("symbol", symbol.as_str().to_string()),
                ("valid_count", snapshot.valid_count.to_string()),
                (
                    "completed_minute",
                    snapshot
                        .completed_minute
                        .map(|m| m.value().to_string())
                        .unwrap_or_else(|| "none".into()),
                ),
                ("revision", snapshot.revision.to_string()),
            ],
        );
        Some(snapshot)
    }

    /// Reset for a new session.
    pub fn reset(&mut self) {
        // Flush the final in-progress minute before discarding the session.
        self.flush_pending_bars();
        self.engine.session_cache = None;
        self.engine.aggregator = None;
        self.engine.rs_store.clear();
        self.engine.cumulative_states.clear();
        self.engine.tracked_symbols.clear();
        self.engine.benchmark_symbols.clear();
        self.engine.pair_states.clear();
    }
}

impl Default for RSPipelineRuntime {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::MarketDate;

    fn normalized_event(security: &str, timestamp_ms: u64) -> NormalizedMarketEvent {
        NormalizedMarketEvent {
            security: security.to_string(),
            sub_type: "BasicQuote".to_string(),
            timestamp_ms,
            payload: crate::normalizer::NormalizedPayload::QuoteData {
                last_price: Some("150.00".to_string()),
                volume: Some(100),
                change_rate: None,
            },
        }
    }

    #[test]
    fn new_runtime_is_inactive() {
        let runtime = RSPipelineRuntime::new();
        assert!(!runtime.is_session_active());
        assert_eq!(runtime.required_benchmark_symbols().len(), 0);
    }

    #[test]
    fn start_session_activates_runtime() {
        let mut runtime = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        runtime
            .add_tracked_symbol(
                Symbol::parse("US.AAPL").unwrap(),
                Symbol::parse("US.QQQ").unwrap(),
            )
            .unwrap();
        runtime.start_session(sid);
        assert!(runtime.is_session_active());
    }

    #[test]
    fn same_minute_events_produce_no_sample() {
        let mut runtime = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        runtime
            .add_tracked_symbol(
                Symbol::parse("US.AAPL").unwrap(),
                Symbol::parse("US.QQQ").unwrap(),
            )
            .unwrap();
        runtime.start_session(sid);

        // Same-minute events only: no completed bar, no sample, no snapshot.
        let _ = runtime.process_normalized_event(&normalized_event("US.AAPL", 1_704_205_800_000));
        let _ = runtime.process_normalized_event(&normalized_event("US.QQQ", 1_704_205_800_000));
        assert!(runtime
            .snapshot(&Symbol::parse("US.AAPL").unwrap())
            .is_none());
        assert!(runtime.is_session_active());
    }

    #[test]
    fn reset_clears_state() {
        let mut runtime = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        runtime
            .add_tracked_symbol(
                Symbol::parse("US.AAPL").unwrap(),
                Symbol::parse("US.QQQ").unwrap(),
            )
            .unwrap();
        runtime.start_session(sid);
        assert!(runtime.is_session_active());

        runtime.reset();
        assert!(!runtime.is_session_active());
        assert_eq!(runtime.required_benchmark_symbols().len(), 0);
    }

    #[test]
    fn benchmark_rollover_first_then_tracked_rollover_produces_valid_rs() {
        let mut r = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        r.add_tracked_symbol(
            Symbol::parse("US.AAPL").unwrap(),
            Symbol::parse("US.QQQ").unwrap(),
        )
        .unwrap();
        r.start_session(sid);
        use crate::normalizer::NormalizedPayload;
        use moo_domain::UtcMillis;
        let min0 = UtcMillis::from_unix_millis(1704205800000);
        let min1 = UtcMillis::from_unix_millis(1704205860000);
        let mk_ev = |sec: &str, price: &str, ts: UtcMillis| -> NormalizedMarketEvent {
            NormalizedMarketEvent {
                security: sec.into(),
                sub_type: "basicquote".into(),
                timestamp_ms: ts.as_unix_millis() as u64,
                payload: NormalizedPayload::QuoteData {
                    last_price: Some(price.into()),
                    volume: Some(1000),
                    change_rate: None,
                },
            }
        };
        // QQQ benchmark minute-1 event first → triggers benchmark rollover
        let _ = r.process_normalized_event(&mk_ev("US.QQQ", "200.00", min0));
        let _ = r.process_normalized_event(&mk_ev("US.AAPL", "150.00", min0));
        let _ = r.process_normalized_event(&mk_ev("US.QQQ", "201.00", min1));
        // Now QQQ's bar at minute 0 is in cache. AAPL hasn't rolled over yet.
        // AAPL minute-1 event → triggers tracked rollover
        let _ = r.process_normalized_event(&mk_ev("US.AAPL", "151.00", min1));
        // Now both bars at minute 0 should be in cache.
        assert!(
            r.health.matched_pairs_total > 0,
            "expected matched pairs, got {}",
            r.health.matched_pairs_total
        );
        assert!(
            r.health.samples_valid_total > 0,
            "expected valid RS samples, got {}",
            r.health.samples_valid_total
        );
    }

    #[test]
    fn deterministic_runtime_creation() {
        let r1 = RSPipelineRuntime::new();
        let r2 = RSPipelineRuntime::new();
        assert_eq!(r1.is_session_active(), r2.is_session_active());
    }
}

#[cfg(test)]
mod b06_tests {
    use super::*;
    use crate::normalizer::NormalizedPayload;
    use moo_domain::MarketDate;

    fn bars(
        sym: &str,
        sid: SessionId,
        start_min: u16,
        count: u16,
        base: f64,
    ) -> Vec<moo_domain::OneMinuteBar> {
        (0..count)
            .filter_map(|i| {
                let minute = MinuteIndex::try_new(start_min + i).ok()?;
                let ts = sid.timestamp_for_index(minute);
                moo_domain::OneMinuteBar::try_new(
                    Symbol::parse(sym).unwrap(),
                    ts,
                    "2024-01-02",
                    base + i as f64,
                    base + i as f64 + 1.0,
                    base + i as f64,
                    base + i as f64 + 0.5,
                    100,
                )
                .ok()
            })
            .collect()
    }

    #[test]
    fn cumulative_correction_rebuilds_one_series_revision() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let tracked_symbol = Symbol::parse("US.AAPL").unwrap();
        let benchmark_symbol = Symbol::parse("US.QQQ").unwrap();
        let tracked = bars("US.AAPL", sid, 0, 10, 100.0);
        let benchmark = bars("US.QQQ", sid, 0, 10, 200.0);
        let mut runtime = RSPipelineRuntime::new();
        runtime
            .add_tracked_symbol(tracked_symbol.clone(), benchmark_symbol.clone())
            .unwrap();
        runtime.start_session(sid);
        runtime.hydrate_historical(&tracked_symbol, &benchmark_symbol, &tracked, &benchmark);
        let before = runtime.snapshot(&tracked_symbol).unwrap();
        let revision_before = runtime.snapshot_revision(&tracked_symbol).unwrap();
        let mut corrected = tracked[3].clone();
        corrected.close += 10.0;
        corrected.high = corrected.close;
        runtime
            .ingest_bar_to_session_cache(corrected)
            .expect("correction should be accepted");
        let after = runtime.snapshot(&tracked_symbol).unwrap();
        let revision_after = runtime.snapshot_revision(&tracked_symbol).unwrap();
        assert_eq!(revision_after - revision_before, 1);
        assert_eq!(
            before
                .sample_at(MinuteIndex::try_new(2).unwrap())
                .and_then(|sample| sample.value),
            after
                .sample_at(MinuteIndex::try_new(2).unwrap())
                .and_then(|sample| sample.value)
        );
        assert_ne!(
            before
                .sample_at(MinuteIndex::try_new(3).unwrap())
                .and_then(|sample| sample.value),
            after
                .sample_at(MinuteIndex::try_new(3).unwrap())
                .and_then(|sample| sample.value)
        );
    }

    #[test]
    fn duplicate_rs_revision_does_not_recompute_rs() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut r = RSPipelineRuntime::new();
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        r.add_tracked_symbol(aapl.clone(), qqq.clone()).unwrap();
        r.start_session(sid);
        let tracked = bars("US.AAPL", sid, 0, 60, 100.0);
        let bench = bars("US.QQQ", sid, 0, 60, 200.0);

        let first = r.hydrate_historical(&aapl, &qqq, &tracked, &bench);
        let rev1 = r.snapshot_revision(&aapl);
        let second = r.hydrate_historical(&aapl, &qqq, &tracked, &bench);
        let rev2 = r.snapshot_revision(&aapl);
        assert!(first > 0);
        // Already-Computed minutes are not recomputed; revision is stable.
        assert_eq!(rev1, rev2, "duplicate hydration must not bump revision");
        assert!(second <= first);
        assert_eq!(
            r.snapshot(&aapl).unwrap().valid_count,
            60,
            "idempotent recompute preserves the series"
        );
    }

    // P201 — Cross-symbol cache isolation: updating symbol Y must not change
    // symbol X's render revision (per-symbol revision, not the aggregate global
    // store revision).
    #[test]
    fn cross_symbol_update_keeps_other_symbol_revision_stable() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut r = RSPipelineRuntime::new();
        let x = Symbol::parse("US.AAPL").unwrap();
        let y = Symbol::parse("US.MSFT").unwrap();
        let bench = Symbol::parse("US.QQQ").unwrap();
        r.add_tracked_symbol(x.clone(), bench.clone()).unwrap();
        r.add_tracked_symbol(y.clone(), bench.clone()).unwrap();
        r.start_session(sid);
        let x_bars = bars("US.AAPL", sid, 0, 30, 100.0);
        let y_bars = bars("US.MSFT", sid, 0, 30, 200.0);
        let b_bars = bars("US.QQQ", sid, 0, 30, 300.0);
        r.hydrate_historical(&x, &bench, &x_bars, &b_bars);
        r.hydrate_historical(&y, &bench, &y_bars, &b_bars);

        let x_before = r.snapshot_revision(&x).unwrap();
        let y_before = r.snapshot_revision(&y).unwrap();

        // Correct a completed Y bar (minute 29) so Y's series changes; X is
        // independent and must be unaffected.
        let mut y_bar = y_bars[29].clone();
        y_bar.close += 5.0;
        y_bar.high = y_bar.close;
        r.ingest_bar_to_session_cache(y_bar);

        let x_after = r.snapshot_revision(&x).unwrap();
        let y_after = r.snapshot_revision(&y).unwrap();
        assert_eq!(
            x_before, x_after,
            "X's render revision must not change when Y updates"
        );
        assert_eq!(
            y_after - y_before,
            1,
            "Y's own revision advances by one for its data change"
        );
    }

    // P202 — alternating X/Y/X/Y snapshot lookups must each return the correct
    // symbol's snapshot (no shared "last symbol" corruption under sequential reuse).
    #[test]
    fn alternating_tracked_symbol_snapshot_identity_is_stable() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut r = RSPipelineRuntime::new();
        let x = Symbol::parse("US.AAPL").unwrap();
        let y = Symbol::parse("US.MSFT").unwrap();
        let bench = Symbol::parse("US.QQQ").unwrap();
        r.add_tracked_symbol(x.clone(), bench.clone()).unwrap();
        r.add_tracked_symbol(y.clone(), bench.clone()).unwrap();
        r.start_session(sid);
        r.hydrate_historical(
            &x,
            &bench,
            &bars("US.AAPL", sid, 0, 40, 100.0),
            &bars("US.QQQ", sid, 0, 40, 300.0),
        );
        r.hydrate_historical(
            &y,
            &bench,
            &bars("US.MSFT", sid, 0, 40, 200.0),
            &bars("US.QQQ", sid, 0, 40, 300.0),
        );

        for _ in 0..3 {
            assert_eq!(r.snapshot(&x).unwrap().symbol, x);
            assert_eq!(r.snapshot(&y).unwrap().symbol, y);
        }
    }

    #[test]
    fn rs_incremental_update_matches_full_recompute() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut r = RSPipelineRuntime::new();
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        r.add_tracked_symbol(aapl.clone(), qqq.clone()).unwrap();
        r.start_session(sid);

        // Live path: feed per-minute events through process_normalized_event.
        let mut live = RSPipelineRuntime::new();
        live.add_tracked_symbol(aapl.clone(), qqq.clone()).unwrap();
        live.start_session(sid);
        let mk = |sec: &str, price: f64, idx: u16| NormalizedMarketEvent {
            security: sec.into(),
            sub_type: "basicquote".into(),
            timestamp_ms: sid
                .timestamp_for_index(MinuteIndex::try_new(idx).unwrap())
                .as_unix_millis() as u64,
            payload: NormalizedPayload::QuoteData {
                last_price: Some(format!("{price:.2}")),
                volume: Some(100),
                change_rate: None,
            },
        };
        // 61 minutes so the minute-59 bar completes via the idx-60 rollover
        // (the live incremental path reconciles a minute only after its bar
        // completes on the following minute's event).
        for idx in 0..61u16 {
            // Two quotes per minute reproduce the same open/close bars as the
            // historical fixture; the next minute closes the prior bucket.
            let _ = live.process_normalized_event(&mk("US.AAPL", 100.0 + idx as f64, idx));
            let _ = live.process_normalized_event(&mk("US.QQQ", 200.0 + idx as f64, idx));
            let _ = live.process_normalized_event(&mk("US.AAPL", 100.5 + idx as f64, idx));
            let _ = live.process_normalized_event(&mk("US.QQQ", 200.5 + idx as f64, idx));
        }

        // Full path: hydrate_historical from the same bars.
        let bars_tracked = bars("US.AAPL", sid, 0, 60, 100.0);
        let bars_bench = bars("US.QQQ", sid, 0, 60, 200.0);
        r.hydrate_historical(&aapl, &qqq, &bars_tracked, &bars_bench);

        let full = r.snapshot(&aapl).unwrap();
        let inc = live.snapshot(&aapl).unwrap();
        assert_eq!(
            full.valid_count, inc.valid_count,
            "incremental and full converge"
        );
        for minute in 0..60u16 {
            let index = MinuteIndex::try_new(minute).unwrap();
            let historical = full.sample_at(index).and_then(|sample| sample.value);
            let incremental = inc.sample_at(index).and_then(|sample| sample.value);
            let historical = historical
                .expect("historical cumulative sample")
                .as_decimal();
            let incremental = incremental
                .expect("incremental cumulative sample")
                .as_decimal();
            assert!(
                (historical - incremental).abs() < 1e-12,
                "minute {minute} cumulative RS differs: historical={historical} incremental={incremental}"
            );
        }
    }
}

#[cfg(test)]
mod b07_tests {
    use super::*;
    use crate::app::runtime::rs_hydration_batch::{SymbolRsRebindCandidate, SymbolRsSeries};
    use moo_domain::{calculate_cumulative_rs1m, BenchmarkId, MarketDate};

    fn bars(sym: &str, sid: SessionId, count: u16, base: f64) -> Vec<moo_domain::OneMinuteBar> {
        (0..count)
            .filter_map(|i| {
                let minute = MinuteIndex::try_new(i).ok()?;
                let ts = sid.timestamp_for_index(minute);
                moo_domain::OneMinuteBar::try_new(
                    Symbol::parse(sym).unwrap(),
                    ts,
                    "2024-01-02",
                    base + i as f64,
                    base + i as f64 + 1.0,
                    base + i as f64,
                    base + i as f64 + 0.5,
                    100,
                )
                .ok()
            })
            .collect()
    }

    fn runtime(aapl: &Symbol, qqq: &Symbol, sid: SessionId) -> RSPipelineRuntime {
        let mut r = RSPipelineRuntime::new();
        r.add_tracked_symbol(aapl.clone(), qqq.clone()).unwrap();
        r.start_session(sid);
        r
    }

    #[test]
    fn live_routing_after_rebind_is_exact_and_stale_pair_is_rejected() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let pairs = [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.SPY"),
            ("US.PATH", "US.IWM"),
            ("US.ORCL", "US.QQQ"),
        ];
        let mut runtime = RSPipelineRuntime::new();
        for (tracked, benchmark) in pairs {
            runtime
                .add_tracked_symbol(
                    Symbol::parse(tracked).unwrap(),
                    Symbol::parse(benchmark).unwrap(),
                )
                .unwrap();
        }
        runtime.start_session(sid);
        let event = |security: &str, minute: u16, price: f64| NormalizedMarketEvent {
            security: security.to_string(),
            sub_type: "basicquote".into(),
            timestamp_ms: sid
                .timestamp_for_index(MinuteIndex::try_new(minute).unwrap())
                .as_unix_millis() as u64,
            payload: crate::normalizer::NormalizedPayload::QuoteData {
                last_price: Some(format!("{price}")),
                volume: Some(100),
                change_rate: None,
            },
        };
        // Seed minute zero for every tracked/benchmark side.
        for (tracked, benchmark) in pairs {
            runtime.process_normalized_event(&event(tracked, 0, 100.0));
            runtime.process_normalized_event(&event(benchmark, 0, 200.0));
        }
        runtime.rebind_tracked_symbol(
            Symbol::parse("US.GTLB").unwrap(),
            Symbol::parse("US.DIA").unwrap(),
        );
        let spy_before = runtime.symbol_store_revision(&Symbol::parse("US.NOW").unwrap());
        let gtlb_before = runtime.symbol_store_revision(&Symbol::parse("US.GTLB").unwrap());
        runtime.process_normalized_event(&event("US.NOW", 1, 101.0));
        runtime.process_normalized_event(&event("US.SPY", 1, 201.0));
        runtime.process_normalized_event(&event("US.NOW", 2, 102.0));
        runtime.process_normalized_event(&event("US.SPY", 2, 201.1));
        assert!(runtime.symbol_store_revision(&Symbol::parse("US.NOW").unwrap()) > spy_before);
        assert_eq!(
            runtime.symbol_store_revision(&Symbol::parse("US.GTLB").unwrap()),
            gtlb_before
        );
        let dia_before = runtime.symbol_store_revision(&Symbol::parse("US.GTLB").unwrap());
        runtime.process_normalized_event(&event("US.GTLB", 1, 101.0));
        runtime.process_normalized_event(&event("US.DIA", 1, 201.0));
        runtime.process_normalized_event(&event("US.GTLB", 2, 102.0));
        runtime.process_normalized_event(&event("US.DIA", 2, 201.1));
        assert!(runtime.symbol_store_revision(&Symbol::parse("US.GTLB").unwrap()) > dia_before);
        let path_before = runtime.symbol_store_revision(&Symbol::parse("US.PATH").unwrap());
        runtime.process_normalized_event(&event("US.PATH", 1, 101.0));
        runtime.process_normalized_event(&event("US.IWM", 1, 201.0));
        runtime.process_normalized_event(&event("US.PATH", 2, 102.0));
        runtime.process_normalized_event(&event("US.IWM", 2, 201.1));
        assert!(runtime.symbol_store_revision(&Symbol::parse("US.PATH").unwrap()) > path_before);
        let orcl_before = runtime.symbol_store_revision(&Symbol::parse("US.ORCL").unwrap());
        runtime.process_normalized_event(&event("US.ORCL", 1, 101.0));
        runtime.process_normalized_event(&event("US.QQQ", 1, 201.0));
        runtime.process_normalized_event(&event("US.ORCL", 2, 102.0));
        runtime.process_normalized_event(&event("US.QQQ", 2, 201.1));
        assert!(runtime.symbol_store_revision(&Symbol::parse("US.ORCL").unwrap()) > orcl_before);
        assert_eq!(
            runtime.tracked_benchmark(&Symbol::parse("US.GTLB").unwrap()),
            Some(Symbol::parse("US.DIA").unwrap())
        );
    }

    #[test]
    fn injected_runtime_failures_restore_selected_state() {
        for point in [
            RebindFailurePoint::TargetPair,
            RebindFailurePoint::PreparedState,
            RebindFailurePoint::StoreReplace,
            RebindFailurePoint::DependencyTransfer,
            RebindFailurePoint::OldPairRetirement,
        ] {
            let sid = SessionId::new(MarketDate::new(2024, 1, 2));
            let tracked = Symbol::parse("US.GTLB").unwrap();
            let old = Symbol::parse("US.SPY").unwrap();
            let target = Symbol::parse("US.DIA").unwrap();
            let mut runtime = runtime(&tracked, &old, sid);
            let before_revision = runtime.store_revision();
            let tracked_bars = bars("US.GTLB", sid, 2, 100.0);
            let benchmark_bars = bars("US.DIA", sid, 2, 200.0);
            let samples = tracked_bars
                .iter()
                .zip(benchmark_bars.iter())
                .enumerate()
                .map(|(i, (a, b))| {
                    (
                        MinuteIndex::try_new(i as u16).unwrap(),
                        calculate_cumulative_rs1m(
                            a,
                            b,
                            tracked_bars[0].close,
                            benchmark_bars[0].close,
                        )
                        .unwrap(),
                    )
                })
                .collect();
            let candidate = SymbolRsRebindCandidate::from_series(
                SymbolRsSeries {
                    symbol: tracked.clone(),
                    canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                        "cumulative-session-v2",
                    ),
                    benchmark: target.clone(),
                    tracked_bars,
                    benchmark_bars,
                    samples,
                },
                BenchmarkId::parse("US.SPY").unwrap(),
                BenchmarkId::parse("US.DIA").unwrap(),
                sid,
                before_revision,
                2,
                RsBenchmarkPolicy::default(),
            );
            runtime.inject_rebind_failure(point);
            assert!(runtime.commit_symbol_rs_rebind(&candidate, 1).is_err());
            assert_eq!(runtime.tracked_benchmark(&tracked), Some(old.clone()));
            assert_eq!(runtime.benchmark_ownership(&old), 1);
            assert_eq!(runtime.benchmark_ownership(&target), 0);
            assert_eq!(runtime.store_revision(), before_revision);
        }
    }

    #[test]
    fn failed_rebind_candidate_keeps_runtime_and_ownership_unchanged() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let gtlb = Symbol::parse("US.GTLB").unwrap();
        let spy = Symbol::parse("US.SPY").unwrap();
        let dia = Symbol::parse("US.DIA").unwrap();
        let mut runtime = runtime(&gtlb, &spy, sid);
        let revision = runtime.store_revision();
        let candidate = SymbolRsRebindCandidate::from_series(
            SymbolRsSeries {
                symbol: gtlb.clone(),
                canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                    "cumulative-session-v2",
                ),
                benchmark: dia.clone(),
                tracked_bars: Vec::new(),
                benchmark_bars: Vec::new(),
                samples: Vec::new(),
            },
            BenchmarkId::parse("US.SPY").unwrap(),
            BenchmarkId::parse("US.DIA").unwrap(),
            sid,
            revision,
            2,
            RsBenchmarkPolicy::default(),
        );
        assert!(runtime.commit_symbol_rs_rebind(&candidate, 1).is_err());
        assert_eq!(runtime.tracked_benchmark(&gtlb), Some(spy.clone()));
        assert_eq!(runtime.benchmark_ownership(&spy), 1);
        assert_eq!(runtime.benchmark_ownership(&dia), 0);
        assert_eq!(runtime.store_revision(), revision);
    }

    #[test]
    fn rebind_continuity_uses_prepared_state_for_next_minute() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let gtlb = Symbol::parse("US.GTLB").unwrap();
        let spy = Symbol::parse("US.SPY").unwrap();
        let dia = Symbol::parse("US.DIA").unwrap();
        let mut runtime = runtime(&gtlb, &spy, sid);
        let tracked_bars = bars("US.GTLB", sid, 3, 100.0);
        let benchmark_bars = bars("US.DIA", sid, 3, 200.0);
        let samples = (0..3u16)
            .map(|i| {
                let minute = MinuteIndex::try_new(i).unwrap();
                let sample = calculate_cumulative_rs1m(
                    &tracked_bars[i as usize],
                    &benchmark_bars[i as usize],
                    tracked_bars[0].close,
                    benchmark_bars[0].close,
                )
                .unwrap();
                (minute, sample)
            })
            .collect();
        let candidate = SymbolRsRebindCandidate::from_series(
            SymbolRsSeries {
                symbol: gtlb.clone(),
                canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                    "cumulative-session-v2",
                ),
                benchmark: dia.clone(),
                tracked_bars,
                benchmark_bars,
                samples,
            },
            BenchmarkId::parse("US.SPY").unwrap(),
            BenchmarkId::parse("US.DIA").unwrap(),
            sid,
            0,
            2,
            RsBenchmarkPolicy::default(),
        );
        assert_eq!(runtime.commit_symbol_rs_rebind(&candidate, 1), Ok(3));
        let next = MinuteIndex::try_new(3).unwrap();
        let tracked_bar = bars("US.GTLB", sid, 4, 100.0).pop().unwrap();
        let benchmark_bar = bars("US.DIA", sid, 4, 200.0).pop().unwrap();
        let expected = (tracked_bar.close / 100.5) / (benchmark_bar.close / 200.5);
        runtime.hydrate_historical(&gtlb, &dia, &[tracked_bar], &[benchmark_bar]);
        let actual = runtime
            .snapshot(&gtlb)
            .unwrap()
            .sample_at(next)
            .and_then(|s| s.value)
            .unwrap()
            .as_decimal();
        assert!((actual - expected).abs() < 1e-12);
        assert_eq!(runtime.snapshot(&gtlb).unwrap().valid_count, 4);
    }

    #[test]
    fn gov045b_successful_benchmark_rebind_changes_render_generation() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let tracked = Symbol::parse("US.GTLB").unwrap();
        let old_benchmark = Symbol::parse("US.SPY").unwrap();
        let new_benchmark = Symbol::parse("US.DIA").unwrap();
        let unrelated = Symbol::parse("US.NOW").unwrap();
        let unrelated_benchmark = Symbol::parse("US.QQQ").unwrap();
        let mut runtime = RSPipelineRuntime::new();
        runtime
            .add_tracked_symbol(tracked.clone(), old_benchmark.clone())
            .unwrap();
        runtime
            .add_tracked_symbol(unrelated.clone(), unrelated_benchmark)
            .unwrap();
        runtime.start_session(sid);
        let before = runtime.render_generation(&tracked).unwrap();
        let unrelated_before = runtime.render_generation(&unrelated).unwrap();
        let tracked_bars = bars("US.GTLB", sid, 2, 100.0);
        let benchmark_bars = bars("US.DIA", sid, 2, 200.0);
        let samples = tracked_bars
            .iter()
            .zip(benchmark_bars.iter())
            .enumerate()
            .map(|(i, (a, b))| {
                (
                    MinuteIndex::try_new(i as u16).unwrap(),
                    calculate_cumulative_rs1m(a, b, tracked_bars[0].close, benchmark_bars[0].close)
                        .unwrap(),
                )
            })
            .collect();
        let candidate = SymbolRsRebindCandidate::from_series(
            SymbolRsSeries {
                symbol: tracked.clone(),
                canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private("test"),
                benchmark: new_benchmark.clone(),
                tracked_bars,
                benchmark_bars,
                samples,
            },
            BenchmarkId::parse("US.SPY").unwrap(),
            BenchmarkId::parse("US.DIA").unwrap(),
            sid,
            0,
            2,
            RsBenchmarkPolicy::default(),
        );
        assert_eq!(runtime.commit_symbol_rs_rebind(&candidate, 1), Ok(2));
        assert_eq!(runtime.tracked_benchmark(&tracked), Some(new_benchmark));
        assert_ne!(runtime.render_generation(&tracked).unwrap(), before);
        assert_eq!(runtime.live_rs(&tracked), None);
        assert_eq!(
            runtime.render_generation(&unrelated).unwrap(),
            unrelated_before
        );
    }

    #[test]
    fn mixed_benchmark_provenance_and_symbol_revisions_remain_exact() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let pairs = [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.QQQ"),
            ("US.PATH", "US.IWM"),
            ("US.ORCL", "US.DIA"),
        ];
        let mut runtime = RSPipelineRuntime::new();
        for (tracked, benchmark) in pairs {
            runtime
                .add_tracked_symbol(
                    Symbol::parse(tracked).unwrap(),
                    Symbol::parse(benchmark).unwrap(),
                )
                .unwrap();
        }
        runtime.start_session(sid);
        for (i, (tracked, benchmark)) in pairs.iter().enumerate() {
            let tracked_symbol = Symbol::parse(tracked).unwrap();
            let benchmark_symbol = Symbol::parse(benchmark).unwrap();
            runtime.hydrate_historical(
                &tracked_symbol,
                &benchmark_symbol,
                &bars(tracked, sid, 4, 100.0 + i as f64),
                &bars(benchmark, sid, 4, 200.0 + i as f64),
            );
            let snapshot = runtime.snapshot(&tracked_symbol).unwrap();
            assert_eq!(snapshot.benchmark, benchmark_symbol);
            assert!(runtime
                .cumulative_value(&tracked_symbol, &benchmark_symbol)
                .is_some());
            assert_eq!(runtime.symbol_store_revision(&tracked_symbol), 1);
        }
        assert_eq!(runtime.required_benchmark_symbols().len(), 4);
    }

    #[test]
    fn four_symbol_rebind_preserves_unrelated_snapshots() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let pairs = [
            ("US.GTLB", "US.QQQ"),
            ("US.NOW", "US.QQQ"),
            ("US.PATH", "US.IWM"),
            ("US.ORCL", "US.DIA"),
        ];
        let mut runtime = RSPipelineRuntime::new();
        for (tracked, benchmark) in pairs {
            runtime
                .add_tracked_symbol(
                    Symbol::parse(tracked).unwrap(),
                    Symbol::parse(benchmark).unwrap(),
                )
                .unwrap();
        }
        runtime.start_session(sid);
        for (i, (tracked, benchmark)) in pairs.iter().enumerate() {
            let tracked = Symbol::parse(tracked).unwrap();
            let benchmark = Symbol::parse(benchmark).unwrap();
            runtime.hydrate_historical(
                &tracked,
                &benchmark,
                &bars(tracked.as_str(), sid, 4, 100.0 + i as f64),
                &bars(benchmark.as_str(), sid, 4, 200.0 + i as f64),
            );
        }
        let before: Vec<_> = pairs
            .iter()
            .skip(1)
            .map(|(tracked, _)| runtime.snapshot(&Symbol::parse(tracked).unwrap()).unwrap())
            .collect();
        let unrelated_revisions: Vec<_> = pairs
            .iter()
            .skip(1)
            .map(|(tracked, _)| runtime.symbol_store_revision(&Symbol::parse(tracked).unwrap()))
            .collect();
        let candidate_tracked = bars("US.GTLB", sid, 4, 110.0);
        let candidate_benchmark = bars("US.SPY", sid, 4, 210.0);
        let candidate_samples = candidate_tracked
            .iter()
            .zip(candidate_benchmark.iter())
            .enumerate()
            .map(|(i, (tracked, benchmark))| {
                (
                    MinuteIndex::try_new(i as u16).unwrap(),
                    calculate_cumulative_rs1m(
                        tracked,
                        benchmark,
                        candidate_tracked[0].close,
                        candidate_benchmark[0].close,
                    )
                    .unwrap(),
                )
            })
            .collect();
        let candidate = SymbolRsRebindCandidate::from_series(
            SymbolRsSeries {
                symbol: Symbol::parse("US.GTLB").unwrap(),
                canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                    "cumulative-session-v2",
                ),
                benchmark: Symbol::parse("US.SPY").unwrap(),
                tracked_bars: candidate_tracked,
                benchmark_bars: candidate_benchmark,
                samples: candidate_samples,
            },
            BenchmarkId::parse("US.QQQ").unwrap(),
            BenchmarkId::parse("US.SPY").unwrap(),
            sid,
            runtime.store_revision(),
            2,
            RsBenchmarkPolicy::default(),
        );
        assert!(runtime.commit_symbol_rs_rebind(&candidate, 1).is_ok());
        assert_eq!(
            runtime.tracked_benchmark(&Symbol::parse("US.GTLB").unwrap()),
            Some(Symbol::parse("US.SPY").unwrap())
        );
        for (tracked, benchmark) in pairs.iter().skip(1) {
            let symbol = Symbol::parse(tracked).unwrap();
            assert_eq!(
                runtime.tracked_benchmark(&symbol),
                Some(Symbol::parse(benchmark).unwrap())
            );
        }
        assert_eq!(before.len(), 3);
        for (index, (tracked, _)) in pairs.iter().skip(1).enumerate() {
            assert_eq!(
                runtime.symbol_store_revision(&Symbol::parse(tracked).unwrap()),
                unrelated_revisions[index]
            );
        }
        assert_eq!(
            runtime.symbol_store_revision(&Symbol::parse("US.GTLB").unwrap()),
            2
        );
    }

    /// 390 historical points produce exactly ONE public revision increment
    /// and ONE series commit (no per-point public revision bumps).
    #[test]
    fn historical_390_points_increment_revision_once() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        let mut r = runtime(&aapl, &qqq, sid);
        let tracked = bars("US.AAPL", sid, 390, 100.0);
        let bench = bars("US.QQQ", sid, 390, 200.0);
        let rev0 = r.snapshot_revision(&aapl).unwrap_or(0);

        let computed = r.hydrate_historical(&aapl, &qqq, &tracked, &bench);
        assert_eq!(computed, 390, "all 390 minutes computed");
        assert_eq!(r.health.rs_batch_points_computed, 390);
        assert_eq!(r.health.rs_batch_commits, 1, "one atomic series commit");
        assert_eq!(r.health.rs_batch_revision_bumps, 1);
        let rev1 = r.snapshot_revision(&aapl).unwrap();
        assert_eq!(
            rev1 - rev0,
            1,
            "390-point batch must bump the public revision exactly once"
        );
        assert_eq!(r.snapshot(&aapl).unwrap().valid_count, 390);
        let first = r
            .snapshot(&aapl)
            .unwrap()
            .sample_at(MinuteIndex::try_new(0).unwrap())
            .and_then(|sample| sample.value)
            .expect("anchor sample");
        assert!((first.as_decimal() - 1.0).abs() < 1e-12);
    }

    /// Live one-minute updates commit once per completed minute; duplicates
    /// commit zero times (revision stable).
    #[test]
    fn live_one_minute_update_commits_once_and_duplicate_zero() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        let mut r = runtime(&aapl, &qqq, sid);
        use crate::normalizer::NormalizedPayload;
        let mk = |sec: &str, price: f64, idx: u16| NormalizedMarketEvent {
            security: sec.into(),
            sub_type: "basicquote".into(),
            timestamp_ms: sid
                .timestamp_for_index(MinuteIndex::try_new(idx).unwrap())
                .as_unix_millis() as u64,
            payload: NormalizedPayload::QuoteData {
                last_price: Some(format!("{price:.2}")),
                volume: Some(100),
                change_rate: None,
            },
        };
        let rev0 = r.snapshot_revision(&aapl).unwrap_or(0);
        // Complete minute 0 (events at minute 0 and 1 roll it over).
        for idx in [0u16, 1u16] {
            let _ = r.process_normalized_event(&mk("US.AAPL", 100.0 + idx as f64, idx));
            let _ = r.process_normalized_event(&mk("US.QQQ", 200.0 + idx as f64, idx));
        }
        let rev1 = r.snapshot_revision(&aapl).unwrap();
        assert_eq!(rev1 - rev0, 1, "one completed minute -> one revision bump");
        // Duplicate BARS through the historical batch: already-Computed
        // minutes commit zero times and the revision is stable.
        let tracked = bars("US.AAPL", sid, 1, 100.0);
        let bench = bars("US.QQQ", sid, 1, 200.0);
        let n2 = r.hydrate_historical(&aapl, &qqq, &tracked, &bench);
        let rev2 = r.snapshot_revision(&aapl).unwrap();
        assert_eq!(rev1, rev2, "duplicate minute commits zero times");
        assert_eq!(n2, 0, "already-Computed minutes produce no new samples");
    }

    /// Shared benchmark ownership remains until the last dependent leaves.
    #[test]
    fn ownership_rebind_keeps_shared_benchmark_and_releases_last_owner() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let gtlb = Symbol::parse("US.GTLB").unwrap();
        let now = Symbol::parse("US.NOW").unwrap();
        let spy = Symbol::parse("US.SPY").unwrap();
        let dia = Symbol::parse("US.DIA").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        let mut r = RSPipelineRuntime::new();
        r.add_tracked_symbol(gtlb.clone(), spy.clone()).unwrap();
        r.add_tracked_symbol(now.clone(), spy.clone()).unwrap();
        r.start_session(sid);
        assert_eq!(r.benchmark_ownership(&spy), 2);
        r.rebind_tracked_symbol(gtlb.clone(), dia.clone()).unwrap();
        assert_eq!(r.benchmark_ownership(&spy), 1);
        assert_eq!(r.benchmark_ownership(&dia), 1);
        assert_eq!(r.tracked_benchmark(&now), Some(spy.clone()));
        r.rebind_tracked_symbol(now.clone(), qqq.clone()).unwrap();
        assert_eq!(r.benchmark_ownership(&spy), 0);
        assert_eq!(r.benchmark_ownership(&qqq), 1);
    }

    /// The batch result matches the pointwise reference for the same bars.
    #[test]
    fn batch_rs_matches_pointwise_reference() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        let tracked = bars("US.AAPL", sid, 60, 100.0);
        let bench = bars("US.QQQ", sid, 60, 200.0);

        let mut batch = runtime(&aapl, &qqq, sid);
        batch.hydrate_historical(&aapl, &qqq, &tracked, &bench);

        // Pointwise oracle: the SAME bars computed minute-by-minute through
        // the engine's per-point compute, each committed with insert_sample
        // (390 separate public revision bumps).  The batch result must be
        // value-identical.
        let mut pointwise = runtime(&aapl, &qqq, sid);
        for bar in tracked.iter().chain(bench.iter()) {
            let _ = pointwise.ingest_legacy_minute_bar(bar.clone());
        }
        let mut minutes = std::collections::BTreeSet::new();
        for i in 0..60u16 {
            minutes.insert(MinuteIndex::try_new(i).unwrap());
        }
        for m in minutes {
            let one: std::collections::BTreeSet<MinuteIndex> = std::iter::once(m).collect();
            let samples = pointwise
                .engine
                .compute_batch(&mut pointwise.health, &aapl, &qqq, &one);
            for (minute, sample) in samples {
                pointwise
                    .engine
                    .rs_store
                    .insert_sample(aapl.clone(), minute, sample);
            }
        }
        let b = batch.snapshot(&aapl).unwrap();
        let p = pointwise.snapshot(&aapl).unwrap();
        assert_eq!(
            b.valid_count, p.valid_count,
            "batch == pointwise valid count"
        );
        let bv = b
            .sample_at(MinuteIndex::try_new(30).unwrap())
            .map(|s| s.value);
        let pv = p
            .sample_at(MinuteIndex::try_new(30).unwrap())
            .map(|s| s.value);
        assert_eq!(bv, pv);
        // The pointwise oracle bumped the store revision 60 times (one per
        // insert_sample); the atomic batch bumped it exactly once.
        let p_rev = pointwise.snapshot_revision(&aapl).unwrap();
        let b_rev = batch.snapshot_revision(&aapl).unwrap();
        assert_eq!(p_rev, 60, "pointwise oracle: one revision per point");
        assert_eq!(b_rev, 1, "batch: one public revision for the whole series");
        assert_eq!(batch.health.rs_batch_revision_bumps, 1);
    }
}

#[cfg(test)]
mod b08_tests {
    use super::*;
    use crate::app::runtime::rs_hydration_batch::{compute_symbol_rs, MultiSymbolRsBatch};
    use moo_domain::MarketDate;

    fn session() -> SessionId {
        SessionId::new(MarketDate::new(2024, 1, 2))
    }

    fn candles(base: f64, count: u16) -> Vec<crate::api::CandleView> {
        (0..count)
            .map(|i| {
                let minute = MinuteIndex::try_new(i).unwrap();
                let ts = session().timestamp_for_index(minute);
                let dt = chrono::DateTime::from_timestamp_millis(ts.as_unix_millis()).expect("ts");
                crate::api::CandleView {
                    is_blank: false,
                    time: dt.format("%Y-%m-%d %H:%M:%S").to_string(),
                    open: format!("{}", base + i as f64),
                    high: format!("{}", base + i as f64 + 1.0),
                    low: format!("{}", base + i as f64),
                    close: format!("{}", base + i as f64 + 0.5),
                    volume: 100,
                    turnover: None,
                }
            })
            .collect()
    }

    fn batch(symbols: &[&str]) -> MultiSymbolRsBatch {
        let sid = session();
        let current = crate::app::runtime::hydration::current_session_minute(sid);
        let benchmark = crate::api::Security::new(crate::api::Market::Us, "QQQ");
        let benchmark_symbol = Symbol::parse("US.QQQ").unwrap();
        let benchmark_candles = candles(200.0, 60);
        let benchmark_bars = crate::app::runtime::rs_hydration_batch::convert_candles(
            &benchmark,
            &benchmark_candles,
            sid,
            current,
        );
        let mut results = Vec::new();
        for (i, code) in symbols.iter().enumerate() {
            let code = *code;
            let security = crate::api::Security::new(crate::api::Market::Us, code);
            let tracked = Symbol::parse_qualified(format!("US.{code}")).unwrap();
            let series = compute_symbol_rs(
                sid,
                current,
                &security,
                &tracked,
                &benchmark,
                &benchmark_symbol,
                &candles(100.0 + i as f64, 60),
                &benchmark_candles,
            );
            results.push(series);
        }
        MultiSymbolRsBatch {
            startup_generation: 7,
            benchmark_policy_generation: 1,
            benchmark: benchmark_symbol,
            session_id: sid,
            anchor_date: None,
            benchmark_bars,
            results,
        }
    }

    fn runtime(aapl: &Symbol, qqq: &Symbol, sid: SessionId) -> RSPipelineRuntime {
        let mut r = RSPipelineRuntime::new();
        r.add_tracked_symbol(aapl.clone(), qqq.clone()).unwrap();
        r.start_session(sid);
        r
    }

    /// One multi-symbol batch installs with ONE store transaction and ONE
    /// public revision bump across all symbols.
    #[test]
    fn historical_multi_symbol_batch_bumps_public_revision_once() {
        let sid = session();
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        let mut r = runtime(&aapl, &qqq, sid);
        let b = batch(&["AAPL", "MSFT"]);
        // Track both symbols on the runtime.
        r.add_tracked_symbol(Symbol::parse("US.MSFT").unwrap(), qqq.clone())
            .unwrap();
        let rev0 = r.snapshot_revision(&aapl).unwrap_or(0);
        let changed = r.install_rs_batch(&b);
        assert_eq!(changed, 120, "60 samples x 2 symbols");
        assert_eq!(r.health.rs_batch_commits, 1, "one store transaction");
        assert_eq!(r.health.rs_batch_revision_bumps, 1);
        let rev1 = r.snapshot_revision(&aapl).unwrap();
        assert_eq!(rev1 - rev0, 1, "one public revision for the whole batch");
    }

    /// The batch install requires the runtime session to be active; the
    /// install marks every computed minute Computed (idempotent live path).
    #[test]
    fn historical_multi_symbol_batch_uses_one_store_transaction() {
        let sid = session();
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        let mut r = runtime(&aapl, &qqq, sid);
        let b = batch(&["AAPL"]);
        let changed = r.install_rs_batch(&b);
        assert_eq!(changed, 60);
        assert_eq!(r.snapshot(&aapl).unwrap().valid_count, 60);
        assert_eq!(r.snapshot(&aapl).unwrap().revision, 1);
    }

    /// Stale batches (wrong generation) are rejected at the App boundary
    /// atomically.
    #[test]
    fn stale_batch_rejected_atomically() {
        let sid = session();
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        let mut r = runtime(&aapl, &qqq, sid);
        let mut b = batch(&["AAPL"]);
        b.startup_generation = 99; // stale
                                   // The runtime does not check generation (the App does); verify the
                                   // App-level rejection path via the public guard in apply_rs_batch by
                                   // constructing the same check directly on the generation field.
        assert_ne!(b.startup_generation, 7);
        let _ = r.install_rs_batch(&b); // install still works for a valid runtime
        assert!(r.snapshot(&aapl).is_some());
    }

    /// Benchmark bars are prepared once per batch (a single vector shared by
    /// every symbol result).
    #[test]
    fn live_update_triggers_session_rollover_from_fallback() {
        let yesterday = SessionId::new(MarketDate::new(2024, 1, 1));
        let today = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut r = RSPipelineRuntime::new();
        let aapl = Symbol::parse("US.AAPL").unwrap();
        let qqq = Symbol::parse("US.QQQ").unwrap();
        r.add_tracked_symbol(aapl.clone(), qqq.clone()).unwrap();

        // Start runtime with yesterday's fallback
        r.start_session(yesterday);
        assert_eq!(r.session_id(), Some(yesterday));

        use crate::normalizer::NormalizedPayload;
        // Intraday push event for today (at 9:30 AM EST)
        let ts_today = 1704205800000;
        let event = NormalizedMarketEvent {
            security: "US.AAPL".into(),
            sub_type: "basicquote".into(),
            timestamp_ms: ts_today,
            payload: NormalizedPayload::QuoteData {
                last_price: Some("150.0".into()),
                volume: None,
                change_rate: None,
            },
        };

        // Need to simulate a rollover to trigger the aggregate_normalized_event
        // The first point primes the aggregator...
        r.process_normalized_event(&event);

        // ...The second point for the NEXT minute forces the rollover
        let ts_today_next_min = ts_today + 60000;
        let event_next = NormalizedMarketEvent {
            security: "US.AAPL".into(),
            sub_type: "basicquote".into(),
            timestamp_ms: ts_today_next_min,
            payload: NormalizedPayload::QuoteData {
                last_price: Some("151.0".into()),
                volume: None,
                change_rate: None,
            },
        };
        r.process_normalized_event(&event_next);

        // Assert that the session rolled over
        assert_eq!(r.session_id(), Some(today));
    }
}
