use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheMetricsSnapshot {
    pub hits: u64,
    pub negative_hits: u64,
    pub misses: u64,
    pub expired: u64,
    pub loads: u64,
    pub load_errors: u64,
    pub suppressed_loads: u64,
    pub insertions: u64,
    pub evictions: u64,
    pub stale_served: u64,
    pub current_entries: usize,
}

#[derive(Debug, Default)]
pub(super) struct CacheMetrics {
    pub hits: AtomicU64,
    pub negative_hits: AtomicU64,
    pub misses: AtomicU64,
    pub expired: AtomicU64,
    pub loads: AtomicU64,
    pub load_errors: AtomicU64,
    pub suppressed_loads: AtomicU64,
    pub insertions: AtomicU64,
    pub evictions: AtomicU64,
    pub stale_served: AtomicU64,
}

impl CacheMetrics {
    pub fn snapshot(&self, current_entries: usize) -> CacheMetricsSnapshot {
        let load = |value: &AtomicU64| value.load(Ordering::Relaxed);
        CacheMetricsSnapshot {
            hits: load(&self.hits),
            negative_hits: load(&self.negative_hits),
            misses: load(&self.misses),
            expired: load(&self.expired),
            loads: load(&self.loads),
            load_errors: load(&self.load_errors),
            suppressed_loads: load(&self.suppressed_loads),
            insertions: load(&self.insertions),
            evictions: load(&self.evictions),
            stale_served: load(&self.stale_served),
            current_entries,
        }
    }
}
