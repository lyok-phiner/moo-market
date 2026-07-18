use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Metric {
    StartupFirstFrame,
    StartupDataReady,
    FirstLiveQuote,
    FrameRender,
    IpcRoundTrip,
    OpendConnect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetricSummary {
    pub samples: u64,
    pub total: Duration,
    pub maximum: Duration,
    pub last: Duration,
}

impl Default for MetricSummary {
    fn default() -> Self {
        Self {
            samples: 0,
            total: Duration::ZERO,
            maximum: Duration::ZERO,
            last: Duration::ZERO,
        }
    }
}

impl MetricSummary {
    pub fn average(self) -> Duration {
        if self.samples == 0 {
            Duration::ZERO
        } else {
            self.total / u32::try_from(self.samples).unwrap_or(u32::MAX)
        }
    }

    fn record(&mut self, elapsed: Duration) {
        self.samples = self.samples.saturating_add(1);
        self.total = self.total.saturating_add(elapsed);
        self.maximum = self.maximum.max(elapsed);
        self.last = elapsed;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PerformanceSnapshot {
    pub metrics: std::collections::BTreeMap<Metric, MetricSummary>,
}

#[derive(Debug)]
pub struct Timer {
    metric: Metric,
    started: Instant,
}

impl Timer {
    pub fn start(metric: Metric) -> Self {
        Self {
            metric,
            started: Instant::now(),
        }
    }

    pub fn finish(self) -> Duration {
        let elapsed = self.started.elapsed();
        record(self.metric, elapsed);
        elapsed
    }
}

static METRICS: OnceLock<Mutex<std::collections::BTreeMap<Metric, MetricSummary>>> =
    OnceLock::new();

pub fn record(metric: Metric, elapsed: Duration) {
    let metrics = METRICS.get_or_init(|| Mutex::new(std::collections::BTreeMap::new()));
    let mut metrics = metrics
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    metrics.entry(metric).or_default().record(elapsed);
}

pub fn snapshot() -> PerformanceSnapshot {
    let metrics = METRICS.get_or_init(|| Mutex::new(std::collections::BTreeMap::new()));
    let metrics = metrics
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    PerformanceSnapshot {
        metrics: metrics.clone(),
    }
}

#[doc(hidden)]
pub fn reset() {
    let metrics = METRICS.get_or_init(|| Mutex::new(std::collections::BTreeMap::new()));
    metrics
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
}
