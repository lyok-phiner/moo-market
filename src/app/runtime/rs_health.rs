//! RS-TUI Phase 012A — Runtime Health State
//!
//! Single diagnostic authority for the RS live data path.
//! Counters are incremented from the exact production paths.
//! No per-frame spam. No test-only shortcuts.

use std::cell::Cell;
use std::collections::BTreeMap;

/// Structured health state for the RS live data pipeline.
///
/// One instance owned by `RSPipelineRuntime`.
/// Updated at each production boundary (no test-only incrementors).
#[derive(Debug, Clone)]
pub struct RSLiveDiagnostics {
    // ── Session ──
    pub session_active: bool,
    pub session_date: String,

    // ── Registration ──
    pub tracked_symbol_count: usize,
    pub benchmark_symbols: Vec<String>,

    // ── Transport ──
    pub live_updates_total: u64,
    pub tracked_events_total: u64,
    pub benchmark_events_total: u64,
    pub events_by_symbol: BTreeMap<String, u64>,
    pub qqq_events_total: u64,
    pub last_event_timestamp_by_symbol: BTreeMap<String, String>,

    // ── Normalization ──
    pub normalization_accepted_total: u64,
    pub normalization_rejected_total: u64,
    pub symbol_normalization_failures_total: u64,
    #[allow(dead_code)]
    pub normalization_rejection_reasons: BTreeMap<String, u64>,

    // ── Aggregation ──
    pub aggregator_ingest_total: u64,
    pub rollover_total: u64,
    pub rollover_by_symbol: BTreeMap<String, u64>,
    pub qqq_rollover_total: u64,
    pub last_rollover_timestamp_by_symbol: BTreeMap<String, String>,

    // ── RS processing ──
    pub tracked_bars_total: u64,
    pub benchmark_bars_total: u64,
    pub matched_pairs_total: u64,

    pub samples_attempted_total: u64,
    pub samples_valid_total: u64,
    // BUGFIX-B07 counters: historical batch compute/commit accounting.
    pub rs_batch_points_computed: u64,
    pub rs_batch_commits: u64,
    pub rs_batch_revision_bumps: u64,
    pub samples_invalid_status_total: u64,
    pub samples_from_correction_total: u64,
    pub samples_replaced_previous_total: u64,
    pub reconstructed_minutes_total: u64,
    /// Renderer invocations (Cell so the &App render path can count).
    pub renderer_invocations_total: Cell<u64>,
    pub samples_by_status: BTreeMap<String, u64>,

    // ── Store ──
    // Use Cell for counters updated from &self render path
    pub store_symbol_count: Cell<usize>,
    pub store_total_samples: Cell<u64>,
    pub store_samples_by_symbol: BTreeMap<String, u64>,

    // ── Timestamp provenance ──
    pub ts_events_with_market_time: u64,
    pub ts_events_with_fallback_time: u64,
    pub ts_distinct_minutes: u64,
    pub ts_last_market_source: String,
    pub ts_last_market_ms: i64,
    pub ts_last_fallback_ms: i64,
    // ── Debug ──
    pub debug_rollover_minute_ts: String,
    pub debug_bench_bucket_minute: String,
    pub debug_bench_bucket_key: String,
    pub debug_bench_bucket_found: bool,
    pub debug_bench_same_minute: bool,
    // ── Error ──
    pub diag_error: String,
}

impl RSLiveDiagnostics {
    pub(crate) fn new() -> Self {
        Self {
            session_active: false,
            session_date: String::new(),
            tracked_symbol_count: 0,
            benchmark_symbols: Vec::new(),
            live_updates_total: 0,
            tracked_events_total: 0,
            benchmark_events_total: 0,
            events_by_symbol: BTreeMap::new(),
            qqq_events_total: 0,
            last_event_timestamp_by_symbol: BTreeMap::new(),
            normalization_accepted_total: 0,
            normalization_rejected_total: 0,
            symbol_normalization_failures_total: 0,
            normalization_rejection_reasons: BTreeMap::new(),
            aggregator_ingest_total: 0,
            rollover_total: 0,
            rollover_by_symbol: BTreeMap::new(),
            qqq_rollover_total: 0,
            last_rollover_timestamp_by_symbol: BTreeMap::new(),
            tracked_bars_total: 0,
            benchmark_bars_total: 0,
            matched_pairs_total: 0,
            samples_attempted_total: 0,
            samples_valid_total: 0,
            rs_batch_points_computed: 0,
            rs_batch_commits: 0,
            rs_batch_revision_bumps: 0,
            samples_invalid_status_total: 0,
            samples_from_correction_total: 0,
            samples_replaced_previous_total: 0,
            reconstructed_minutes_total: 0,
            renderer_invocations_total: Cell::new(0),
            samples_by_status: BTreeMap::new(),
            store_symbol_count: Cell::new(0),
            store_total_samples: Cell::new(0),
            store_samples_by_symbol: BTreeMap::new(),
            ts_events_with_market_time: 0,
            ts_events_with_fallback_time: 0,
            ts_distinct_minutes: 0,
            ts_last_market_source: String::new(),
            ts_last_market_ms: 0,
            ts_last_fallback_ms: 0,
            debug_rollover_minute_ts: String::new(),
            debug_bench_bucket_minute: String::new(),
            debug_bench_bucket_key: String::new(),
            debug_bench_bucket_found: false,
            debug_bench_same_minute: false,
            diag_error: String::new(),
        }
    }

    /// Produce a structured health snapshot string.
    /// Deterministic, sorted by key, no per-frame output.
    pub(crate) fn snapshot(&self) -> String {
        let mut lines = Vec::new();
        lines.push("RS LIVE HEALTH".to_string());
        lines.push(format!("session_active={}", self.session_active));
        lines.push(format!("session_date={}", self.session_date));
        lines.push(format!("tracked_symbols={}", self.tracked_symbol_count));
        lines.push(format!("benchmark_symbols={:?}", self.benchmark_symbols));
        lines.push(format!("live_updates_total={}", self.live_updates_total));
        lines.push(format!(
            "tracked_events_total={}",
            self.tracked_events_total
        ));
        lines.push(format!(
            "benchmark_events_total={}",
            self.benchmark_events_total
        ));
        lines.push(format!("qqq_events_total={}", self.qqq_events_total));

        lines.push(format!("events_by_symbol={:?}", self.events_by_symbol));

        lines.push(format!(
            "normalization_accepted={}",
            self.normalization_accepted_total
        ));
        lines.push(format!(
            "normalization_rejected={}",
            self.normalization_rejected_total
        ));
        lines.push(format!(
            "symbol_normalization_failures_total={}",
            self.symbol_normalization_failures_total
        ));

        lines.push(format!(
            "aggregator_ingest_total={}",
            self.aggregator_ingest_total
        ));
        lines.push(format!("rollover_total={}", self.rollover_total));
        lines.push(format!("qqq_rollover_total={}", self.qqq_rollover_total));

        lines.push(format!("tracked_bars_total={}", self.tracked_bars_total));
        lines.push(format!(
            "benchmark_bars_total={}",
            self.benchmark_bars_total
        ));
        lines.push(format!("matched_pairs_total={}", self.matched_pairs_total));

        lines.push(format!(
            "samples_attempted_total={}",
            self.samples_attempted_total
        ));
        lines.push(format!("samples_valid_total={}", self.samples_valid_total));
        lines.push(format!(
            "samples_invalid_status_total={}",
            self.samples_invalid_status_total
        ));
        lines.push(format!(
            "samples_from_correction_total={}",
            self.samples_from_correction_total
        ));
        lines.push(format!(
            "samples_replaced_previous_total={}",
            self.samples_replaced_previous_total
        ));
        lines.push(format!(
            "reconstructed_minutes_total={}",
            self.reconstructed_minutes_total
        ));
        lines.push(format!(
            "rs_batch_points_computed={}",
            self.rs_batch_points_computed
        ));
        lines.push(format!("rs_batch_commits={}", self.rs_batch_commits));
        lines.push(format!(
            "rs_batch_revision_bumps={}",
            self.rs_batch_revision_bumps
        ));
        lines.push(format!(
            "renderer_invocations_total={}",
            self.renderer_invocations_total.get()
        ));
        lines.push(format!("samples_by_status={:?}", self.samples_by_status));

        lines.push(format!(
            "store_symbol_count={}",
            self.store_symbol_count.get()
        ));
        lines.push(format!(
            "store_total_samples={}",
            self.store_total_samples.get()
        ));
        lines.push(format!(
            "ts_events_with_market_time={}",
            self.ts_events_with_market_time
        ));
        lines.push(format!(
            "ts_events_with_fallback_time={}",
            self.ts_events_with_fallback_time
        ));
        lines.push(format!(
            "ts_distinct_minutes_observed={}",
            self.ts_distinct_minutes
        ));
        if !self.ts_last_market_source.is_empty() {
            lines.push(format!(
                "ts_last_market_source={}",
                self.ts_last_market_source
            ));
        }

        if !self.diag_error.is_empty() {
            lines.push(format!("diag_error={}", self.diag_error));
        }
        if !self.debug_rollover_minute_ts.is_empty() {
            lines.push(format!(
                "debug_rollover_minute_ts={}",
                self.debug_rollover_minute_ts
            ));
            lines.push(format!(
                "debug_bench_bucket_key={}",
                self.debug_bench_bucket_key
            ));
            lines.push(format!(
                "debug_bench_bucket_minute={}",
                self.debug_bench_bucket_minute
            ));
            lines.push(format!(
                "debug_bench_bucket_found={}",
                self.debug_bench_bucket_found
            ));
            lines.push(format!(
                "debug_bench_same_minute={}",
                self.debug_bench_same_minute
            ));
        }

        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_diagnostics_are_empty() {
        let d = RSLiveDiagnostics::new();
        assert_eq!(d.live_updates_total, 0);
        assert_eq!(d.events_by_symbol.len(), 0);
        assert!(!d.session_active);
    }

    #[test]
    fn snapshot_includes_required_fields() {
        let d = RSLiveDiagnostics::new();
        let s = d.snapshot();
        assert!(s.contains("session_active="));
        assert!(s.contains("tracked_symbols="));
        assert!(s.contains("events_by_symbol="));
        assert!(s.contains("rollover_total="));
        assert!(s.contains("matched_pairs_total="));
        assert!(s.contains("samples_valid_total="));
        assert!(s.contains("store_symbol_count="));
    }

    #[test]
    fn snapshot_with_data() {
        let mut d = RSLiveDiagnostics::new();
        d.session_active = true;
        d.live_updates_total = 100;
        d.events_by_symbol.insert("US.AAPL".into(), 50);
        d.events_by_symbol.insert("US.QQQ".into(), 0);
        d.qqq_events_total = 0;
        d.rollover_total = 3;
        d.matched_pairs_total = 0;
        d.samples_valid_total = 0;

        d.diag_error = "missing benchmark bar".into();

        let s = d.snapshot();
        assert!(s.contains("session_active=true"));
        assert!(s.contains("US.AAPL"));
        assert!(s.contains("qqq_events_total=0"));
        assert!(s.contains("diag_error=missing benchmark bar"));
    }
}
