use crate::Security;

/// History period/interval constants matching existing RS requirements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BenchmarkHistoryParams {
    pub kline_period: u8, // 1 = K_1M
    pub lookback_minutes: u16,
}

impl Default for BenchmarkHistoryParams {
    fn default() -> Self {
        Self {
            kline_period: 1,
            lookback_minutes: 390,
        }
    }
}

/// Status of a benchmark series in the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkSeriesStatus {
    Missing,
    Loading,
    Ready,
    Stale,
    Error(BenchmarkSeriesError),
}

/// Specific payload validation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkPayloadError {
    InvalidTimestamp,
    InvalidOhlc,
    NonFiniteValue,
    OutOfOrder,
    DuplicateTimestamp,
    UnsupportedPeriod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkSeriesError {
    NoData,
    InsufficientHistory { actual: usize, required: usize },
    InvalidPayload { reason: BenchmarkPayloadError },
    TemporaryUnavailable,
    IpcFailure,
    InvalidSecurity,
    UnsupportedMarket,
}

/// One cache entry for a benchmark Security's history series.
#[derive(Debug, Clone)]
pub struct BenchmarkSeriesEntry {
    pub security: Security,
    pub status: BenchmarkSeriesStatus,
    pub request_generation: u64,
    pub params: BenchmarkHistoryParams,
    pub updated_at: std::time::Instant,
    /// Normalized series data, populated when Ready.
    pub ready_series: Option<BenchmarkReadySeries>,
    /// Retry state for error entries.
    pub retry: BenchmarkRetryState,
}

/// Normalized bar data for a Ready benchmark series.
#[derive(Debug, Clone)]
pub struct BenchmarkReadySeries {
    pub bar_count: usize,
    pub first_timestamp: String,
    pub last_timestamp: String,
    pub received_at: std::time::Instant,
    /// Actual candle data (open/close/high/low).
    pub candles: Vec<crate::ipc::KlineCandleView>,
}

/// Retry state for a benchmark series entry.
#[derive(Debug, Clone)]
pub struct BenchmarkRetryState {
    pub attempt_count: u32,
    pub next_retry_at: std::time::Instant,
    pub last_err: Option<String>,
}

impl Default for BenchmarkRetryState {
    fn default() -> Self {
        Self {
            attempt_count: 0,
            next_retry_at: std::time::Instant::now(),
            last_err: None,
        }
    }
}

impl BenchmarkSeriesEntry {
    pub fn new(security: Security, params: BenchmarkHistoryParams) -> Self {
        Self {
            security,
            status: BenchmarkSeriesStatus::Missing,
            request_generation: 0,
            params,
            updated_at: std::time::Instant::now(),
            ready_series: None,
            retry: BenchmarkRetryState::default(),
        }
    }

    /// Check whether an incoming result matches this entry for strict routing.
    pub fn matches_request(&self, security: &Security, request_gen: u64, params_hash: u64) -> bool {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.params.hash(&mut h);
        &self.security == security
            && self.request_generation == request_gen
            && h.finish() == params_hash
    }
}

/// The multi-benchmark series cache.
#[derive(Debug, Clone, Default)]
pub struct BenchmarkSeriesCache {
    pub entries: std::collections::BTreeMap<Security, BenchmarkSeriesEntry>,
    pub request_generation: u64,
}

impl BenchmarkSeriesCache {
    /// Reconstruct successful history responses for ready raw series so a new
    /// subject-to-benchmark engine can be populated without a redundant fetch.
    pub fn ready_history_results(&self) -> Vec<crate::ipc::KlineHistoryResult> {
        self.entries
            .values()
            .filter_map(|entry| {
                let series = entry.ready_series.as_ref()?;
                if !matches!(entry.status, BenchmarkSeriesStatus::Ready) {
                    return None;
                }
                Some(crate::ipc::KlineHistoryResult {
                    security: entry.security.clone(),
                    period: crate::KlinePeriod::Min1,
                    status: crate::ipc::KlineHistoryStatus::Ready,
                    candles: series.candles.clone(),
                    message: None,
                })
            })
            .collect()
    }

    /// Compute the set of benchmarks to request given the active plan's unique set.
    pub fn compute_request_diff(
        &mut self,
        required: &std::collections::BTreeSet<Security>,
    ) -> RequestDiff {
        use std::collections::BTreeSet;
        let _params = BenchmarkHistoryParams::default();
        let mut to_request = BTreeSet::new();
        let mut already_ready = BTreeSet::new();
        let mut already_loading = BTreeSet::new();
        let mut stale = BTreeSet::new();
        let mut no_longer_required = BTreeSet::new();

        // Identify no-longer-required
        for sec in self.entries.keys() {
            if !required.contains(sec) {
                no_longer_required.insert(sec.clone());
            }
        }

        for sec in required {
            match self.entries.get(sec) {
                Some(entry) => match &entry.status {
                    BenchmarkSeriesStatus::Ready => {
                        already_ready.insert(sec.clone());
                    }
                    BenchmarkSeriesStatus::Loading | BenchmarkSeriesStatus::Missing => {
                        already_loading.insert(sec.clone());
                    }
                    BenchmarkSeriesStatus::Stale => {
                        stale.insert(sec.clone());
                    }
                    BenchmarkSeriesStatus::Error(_) => {
                        to_request.insert(sec.clone());
                    }
                },
                None => {
                    to_request.insert(sec.clone());
                }
            }
        }

        RequestDiff {
            to_request,
            already_ready,
            already_loading,
            stale,
            no_longer_required,
        }
    }

    /// Invalidate benchmark series whose dependency assignment changed.
    /// Removing the entry prevents a ready series from being reused after a
    /// reassignment while leaving unrelated benchmark inputs untouched.
    pub fn invalidate_benchmarks(&mut self, securities: impl IntoIterator<Item = Security>) {
        for security in securities {
            self.entries.remove(&security);
        }
        self.request_generation = self.request_generation.wrapping_add(1).max(1);
    }

    /// Mark a benchmark as Loading with a new request generation.
    pub fn mark_loading(&mut self, security: &Security) {
        self.request_generation = self.request_generation.wrapping_add(1).max(1);
        let entry = self.entries.entry(security.clone()).or_insert_with(|| {
            BenchmarkSeriesEntry::new(security.clone(), BenchmarkHistoryParams::default())
        });
        entry.status = BenchmarkSeriesStatus::Loading;
        entry.request_generation = self.request_generation;
    }
}

/// Result of comparing required vs cached benchmarks.
#[derive(Debug, Clone)]
pub struct RequestDiff {
    pub to_request: std::collections::BTreeSet<Security>,
    pub already_ready: std::collections::BTreeSet<Security>,
    pub already_loading: std::collections::BTreeSet<Security>,
    pub stale: std::collections::BTreeSet<Security>,
    pub no_longer_required: std::collections::BTreeSet<Security>,
}
