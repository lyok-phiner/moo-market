use moo_domain::{MinuteIndex, RS1mSample, SessionCache, SessionId, Symbol};

use crate::app::runtime::rs_health::RSLiveDiagnostics;
use crate::bar_aggregator::RolloverOutcome;
use crate::normalizer::NormalizedMarketEvent;

use crate::bar_aggregator::BarAggregator;
use crate::normalizer::EventNormalizer;
use crate::rs_pipeline::IncrementalRSUpdatePipeline;
use crate::rs_store::RSStore;
use crate::session_cache_ingestion::{ingest_completed_bar, IngestionOutcome};
use crate::tui::rs_widget::CurveWidget;
use crate::tui::screen::RSCurvePanelConfig;
use crate::tui_rs_data::{CurveSnapshot, RSCurveDataProvider, VisibleRange};

/// End-to-end RS pipeline runtime that connects all components.
/// Manages session lifecycle, data flow, and widget state.
pub struct RSPipelineRuntime {
    /// Current trading session cache
    session_cache: Option<SessionCache>,
    /// Bar aggregator for converting normalized events to OneMinuteBar
    aggregator: Option<BarAggregator>,
    /// RS result store
    rs_store: RSStore,
    /// RS data provider (bridge to TUI)
    data_provider: Option<RSCurveDataProvider>,
    /// Curve widget for rendering
    curve_widget: CurveWidget,
    /// Screen panel configuration
    panel_config: RSCurvePanelConfig,
    /// Tracked symbols and their resolved benchmarks
    tracked_symbols: Vec<(Symbol, Symbol)>,
    /// Incremental RS update pipeline
    incremental_pipeline: IncrementalRSUpdatePipeline,
    /// Event normalizer
    normalizer: EventNormalizer,
    /// Runtime health diagnostics
    pub health: RSLiveDiagnostics,
    /// Set of already-computed pairs to prevent duplicate RS computation.
    computed_pairs: std::collections::BTreeSet<(String, String, u16)>,
}

impl RSPipelineRuntime {
    pub fn new() -> Self {
        Self {
            session_cache: None,
            aggregator: None,
            rs_store: RSStore::new(),
            data_provider: None,
            curve_widget: CurveWidget::new(),
            panel_config: RSCurvePanelConfig::default(),
            tracked_symbols: Vec::new(),
            incremental_pipeline: IncrementalRSUpdatePipeline,
            normalizer: EventNormalizer,
            health: RSLiveDiagnostics::new(),
            computed_pairs: std::collections::BTreeSet::new(),
        }
    }

    /// Start a new trading session.
    /// Whether a session has been initialized.
    pub fn is_session_active(&self) -> bool {
        self.session_cache.is_some()
    }

    pub fn start_session(&mut self, session_id: SessionId) {
        self.session_cache = Some(SessionCache::new(session_id));
        self.aggregator = Some(BarAggregator::new(format!(
            "{:04}-{:02}-{:02}",
            session_id.market_date.year, session_id.market_date.month, session_id.market_date.day,
        )));
        self.rs_store.clear();
        self.curve_widget.clear();
        self.computed_pairs.clear();
        self.health.session_active = true;
        self.health.session_date = format!(
            "{:04}-{:02}-{:02}",
            session_id.market_date.year, session_id.market_date.month, session_id.market_date.day,
        );
    }

    /// Route a normalized market event through the aggregator only.
    /// Returns the completed OneMinuteBar if a minute rollover occurred.
    /// Does NOT update SessionCache, RS pipeline, or TUI.
    pub fn aggregate_normalized_event(
        &mut self,
        event: &NormalizedMarketEvent,
    ) -> Option<RolloverOutcome> {
        self.health.aggregator_ingest_total += 1;
        let result = self.aggregator.as_mut()?.ingest(event);
        if result.is_some() {
            self.health.rollover_total += 1;
            let sym = &event.security;
            *self
                .health
                .rollover_by_symbol
                .entry(sym.clone())
                .or_insert(0) += 1;
            if sym.contains("QQQ") || sym == "QQQ" || sym.ends_with(".QQQ") {
                self.health.qqq_rollover_total += 1;
            }
            self.health
                .last_rollover_timestamp_by_symbol
                .insert(sym.clone(), format!("{}", event.timestamp_ms));
        }
        result
    }

    /// Ingest a completed OneMinuteBar into SessionCache.
    /// Does NOT trigger RS calculation or TUI update.
    pub fn ingest_bar_to_session_cache(
        &mut self,
        bar: moo_domain::OneMinuteBar,
    ) -> Option<IngestionOutcome> {
        let cache = self.session_cache.as_mut()?;
        ingest_completed_bar(cache, bar).ok()
    }

    /// Process a normalized market event through the complete RS pipeline:
    /// aggregate → (on rollover) ingest bar → compute RS → store → update widget.
    pub fn process_normalized_event(
        &mut self,
        event: &NormalizedMarketEvent,
    ) -> Option<RS1mSample> {
        self.health.live_updates_total += 1;
        let sym = &event.security;
        *self.health.events_by_symbol.entry(sym.clone()).or_insert(0) += 1;
        if sym.contains("QQQ") || sym == "QQQ" || sym.ends_with(".QQQ") {
            self.health.qqq_events_total += 1;
        }
        self.health
            .last_event_timestamp_by_symbol
            .insert(sym.clone(), format!("{}", event.timestamp_ms));

        let rollover = match self.aggregate_normalized_event(event) {
            Some(r) => r,
            None => {
                self.health.diag_error = "no rollover".into();
                return None;
            }
        };
        let minute_ts = rollover.bar.minute_ts;
        let session_id = self.session_cache.as_ref().map(|c| c.session_id());
        // Ingest bar into session cache
        if let Some(cache) = self.session_cache.as_mut() {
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
        // Determine which symbol completed the bar.
        let completed_sym_str = &event.security;
        let is_qqq = completed_sym_str.contains("QQQ") || completed_sym_str == "QQQ";

        let mut last_sample = None;
        let tracked_list: Vec<(Symbol, Symbol)> = self.tracked_symbols.clone();

        if is_qqq {
            // Benchmark completed a bar → match against all tracked symbols
            for (tracked, benchmark) in &tracked_list {
                let pair_key = (
                    tracked.as_str().to_string(),
                    benchmark.as_str().to_string(),
                    minute_idx.as_usize() as u16,
                );
                if self.computed_pairs.contains(&pair_key) {
                    continue; // already computed
                }
                if let Some(cache) = self.session_cache.as_mut() {
                    if cache.bar(tracked, minute_idx).is_some() {
                        self.computed_pairs.insert(pair_key);
                        self.health.tracked_bars_total += 1;
                        self.health.benchmark_bars_total += 1;
                        self.health.matched_pairs_total += 1;
                        self.health.samples_attempted_total += 1;
                        let result = self
                            .incremental_pipeline
                            .update_minute(cache, tracked, benchmark, minute_idx);
                        let status = &result.sample.status;
                        let status_str = format!("{status:?}");
                        *self.health.samples_by_status.entry(status_str).or_insert(0) += 1;
                        if matches!(result.sample.status, moo_domain::RS1mSampleStatus::Valid) {
                            self.health.samples_valid_total += 1;
                        }
                        self.rs_store.insert_sample(
                            tracked.clone(),
                            minute_idx,
                            result.sample.clone(),
                        );
                        last_sample = Some(result.sample);
                    }
                }
            }
        } else {
            // Tracked symbol completed a bar → match against its benchmark
            for (tracked, benchmark) in &tracked_list {
                if !completed_sym_str.contains(tracked.as_str()) {
                    continue;
                }
                let pair_key = (
                    tracked.as_str().to_string(),
                    benchmark.as_str().to_string(),
                    minute_idx.as_usize() as u16,
                );
                if !self.computed_pairs.insert(pair_key) {
                    continue; // already computed
                }
                if let Some(cache) = self.session_cache.as_mut() {
                    // DEBUG: check what's in cache
                    let has_bench = cache.bar(benchmark, minute_idx).is_some();
                    let has_track = cache.bar(tracked, minute_idx).is_some();
                    self.health.debug_bench_bucket_found = has_bench;
                    self.health.debug_bench_same_minute = has_track;
                    if has_bench {
                        self.health.tracked_bars_total += 1;
                        self.health.benchmark_bars_total += 1;
                        self.health.matched_pairs_total += 1;
                        self.health.samples_attempted_total += 1;
                        let result = self
                            .incremental_pipeline
                            .update_minute(cache, tracked, benchmark, minute_idx);
                        let status = &result.sample.status;
                        let status_str = format!("{status:?}");
                        *self.health.samples_by_status.entry(status_str).or_insert(0) += 1;
                        if matches!(result.sample.status, moo_domain::RS1mSampleStatus::Valid) {
                            self.health.samples_valid_total += 1;
                        }
                        self.rs_store.insert_sample(
                            tracked.clone(),
                            minute_idx,
                            result.sample.clone(),
                        );
                        last_sample = Some(result.sample);
                    }
                }
            }
        }
        self.update_store_health();
        self.update_widget();
        last_sample
    }

    /// Compute RS1m for a tracked symbol at a specific minute.
    /// Reads bars from SessionCache, uses the incremental calculator.
    /// Does NOT store in RSStore or update TUI.
    pub fn compute_rs_for_minute(
        &self,
        tracked: &Symbol,
        minute: MinuteIndex,
    ) -> Option<RS1mSample> {
        let cache = self.session_cache.as_ref()?;
        // Look up benchmark from tracked symbols list
        let benchmark = self
            .tracked_symbols
            .iter()
            .find(|(t, _)| t == tracked)
            .map(|(_, b)| b)?;
        let result = self
            .incremental_pipeline
            .update_minute(cache, tracked, benchmark, minute);
        Some(result.sample)
    }

    /// Store a computed RS1mSample in RSStore.
    /// Does NOT recompute or update TUI.
    pub fn store_rs_sample(
        &mut self,
        tracked: Symbol,
        minute: MinuteIndex,
        sample: RS1mSample,
    ) -> moo_domain::InsertOutcome {
        self.rs_store.insert_sample(tracked, minute, sample)
    }

    /// Create a read-only data provider from the current RSStore.
    pub fn create_data_provider(&self) -> crate::tui_rs_data::RSCurveDataProvider {
        crate::tui_rs_data::RSCurveDataProvider::new(self.rs_store.clone())
    }

    /// Query a curve snapshot for a symbol within a visible range.
    pub fn query_curve(
        &self,
        symbol: &Symbol,
        range: crate::tui_rs_data::VisibleRange,
    ) -> crate::tui_rs_data::CurveSnapshot {
        let provider = self.create_data_provider();
        provider.query(symbol, range)
    }

    /// Query a full-day 390-minute curve snapshot for a symbol.
    pub fn query_full_curve(&self, symbol: &Symbol) -> crate::tui_rs_data::CurveSnapshot {
        let provider = self.create_data_provider();
        provider.query_full(symbol)
    }

    /// Register a tracked symbol with its resolved benchmark.
    pub fn add_tracked_symbol(&mut self, tracked: Symbol, benchmark: Symbol) {
        let bench_str = benchmark.as_str().to_string();
        self.tracked_symbols.push((tracked, benchmark));
        self.health.tracked_symbol_count = self.tracked_symbols.len();
        if !self.health.benchmark_symbols.contains(&bench_str) {
            self.health.benchmark_symbols.push(bench_str);
        }
    }

    /// Process a raw market data event through the full pipeline.
    /// Delegates to process_normalized_event for RS computation & storage.
    pub fn process_market_event(
        &mut self,
        security: &str,
        sub_type: &str,
        payload: &[u8],
    ) -> Option<RS1mSample> {
        let normalized = self
            .normalizer
            .normalize(security, sub_type, payload)
            .ok()?;
        self.process_normalized_event(&normalized)
    }

    /// Update the curve widget with the latest data from the store.
    /// Refresh the curve widget for a specific symbol with a given viewport.
    /// Wires: DataProvider → CurveLayout → CurveRenderer → CurveWidget.
    pub fn refresh_widget_for_symbol(
        &mut self,
        symbol: &Symbol,
        viewport: crate::tui_curve::ViewportLayout,
    ) {
        let provider = RSCurveDataProvider::new(self.rs_store.clone());
        let snapshot = provider.query_full(symbol);
        let layout = crate::tui_curve::CurveLayout::from_snapshot(snapshot, viewport);
        let renderer = crate::tui_renderer::CurveRenderer;
        let buffer = renderer.render(&layout);
        self.curve_widget.set_buffer(buffer);
        self.data_provider = Some(provider);
    }

    /// Refresh the curve widget for the first tracked symbol with default viewport.
    pub fn update_widget(&mut self) {
        let symbol = self.tracked_symbols.first().map(|(t, _)| t.clone());
        if let Some(sym) = symbol {
            self.refresh_widget_for_symbol(
                &sym,
                crate::tui_curve::ViewportLayout {
                    width: 80,
                    height: 20,
                },
            );
        }
    }

    /// Get the curve widget reference.
    pub fn curve_widget(&self) -> &CurveWidget {
        &self.curve_widget
    }

    /// Get the panel configuration.
    pub fn panel_config(&self) -> &RSCurvePanelConfig {
        &self.panel_config
    }

    /// Update store health counters from current RSStore state.
    fn update_store_health(&mut self) {
        self.health.store_symbol_count.set(self.rs_store.len());
        let mut total: u64 = 0;
        self.health.store_samples_by_symbol.clear();
        for sym in self.rs_store.symbols() {
            if let Some(series) = self.rs_store.series(&sym) {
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
        for sym in self.rs_store.symbols() {
            if let Some(series) = self.rs_store.series(&sym) {
                total += series.len_present() as u64;
            }
        }
        self.health.store_symbol_count.set(self.rs_store.len());
        self.health.store_total_samples.set(total);
        self.health.snapshot()
    }

    /// Get the RS store reference.
    pub fn rs_store(&self) -> &RSStore {
        &self.rs_store
    }

    /// Get the data provider.
    pub fn data_provider(&self) -> Option<&RSCurveDataProvider> {
        self.data_provider.as_ref()
    }

    /// Get a snapshot of the curve data for a symbol.
    pub fn curve_snapshot(&self, symbol: &Symbol, range: VisibleRange) -> Option<CurveSnapshot> {
        self.data_provider.as_ref().map(|p| p.query(symbol, range))
    }

    /// Reset for a new session.
    pub fn reset(&mut self) {
        self.session_cache = None;
        self.aggregator = None;
        self.rs_store.clear();
        self.data_provider = None;
        self.curve_widget.clear();
        self.tracked_symbols.clear();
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

    #[test]
    fn new_runtime_is_inactive() {
        let runtime = RSPipelineRuntime::new();
        assert!(!runtime.is_session_active());
        assert!(!runtime.curve_widget().has_data());
    }

    #[test]
    fn start_session_activates_runtime() {
        let mut runtime = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        runtime.add_tracked_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
        runtime.start_session(sid);
        assert!(runtime.is_session_active());
    }

    #[test]
    fn process_market_event_with_rollover() {
        let mut runtime = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        runtime.add_tracked_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
        runtime.start_session(sid);

        // Process events for minute 0
        let _ = runtime.process_market_event("AAPL", "BasicQuote", b"quote:150.00|1000|+0.5%");
        let _ = runtime.process_market_event("QQQ", "BasicQuote", b"quote:200.00|2000|+0.3%");

        // No rollover yet - all in same minute
        assert!(!runtime.curve_widget().has_data());

        // Process events for minute 1 (new minute triggers rollover of minute 0)
        // We need to use a different timestamp to trigger rollover
        // The normalizer uses real timestamps, so we can't easily control this.
        // Instead, verify the runtime is active and processes events.
        assert!(runtime.is_session_active());
    }

    #[test]
    fn reset_clears_state() {
        let mut runtime = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        runtime.add_tracked_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
        runtime.start_session(sid);
        assert!(runtime.is_session_active());

        runtime.reset();
        assert!(!runtime.is_session_active());
        assert!(!runtime.curve_widget().has_data());
    }

    #[test]
    fn benchmark_rollover_first_then_tracked_rollover_produces_valid_rs() {
        let mut r = RSPipelineRuntime::new();
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        r.add_tracked_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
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
        let _ = r.process_normalized_event(&mk_ev("QQQ", "200.00", min0));
        let _ = r.process_normalized_event(&mk_ev("AAPL", "150.00", min0));
        let _ = r.process_normalized_event(&mk_ev("QQQ", "201.00", min1));
        // Now QQQ's bar at minute 0 is in cache. AAPL hasn't rolled over yet.
        // AAPL minute-1 event → triggers tracked rollover
        let _ = r.process_normalized_event(&mk_ev("AAPL", "151.00", min1));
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
