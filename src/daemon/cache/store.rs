use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    sync::atomic::Ordering,
    time::Duration,
};

use tokio::{
    sync::{Mutex, RwLock},
    time::Instant,
};

use super::{
    clock::Clock,
    metrics::{CacheMetrics, CacheMetricsSnapshot},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheValue<V> {
    Found(V),
    NotFound,
}

#[derive(Debug, Clone)]
struct CacheEntry<V> {
    value: CacheValue<V>,
    inserted_at: Instant,
    expires_at: Instant,
    stale_until: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
pub struct CachePolicy {
    pub found_ttl: Duration,
    pub not_found_ttl: Duration,
    pub stale_if_error: Option<Duration>,
    pub max_entries: usize,
}

#[derive(Debug, Clone)]
pub struct CacheLookup<K, V> {
    pub fresh: HashMap<K, CacheValue<V>>,
    pub stale_found: HashMap<K, V>,
    pub misses: Vec<K>,
}

pub struct TtlCache<K, V, C> {
    policy: CachePolicy,
    clock: C,
    entries: RwLock<HashMap<K, CacheEntry<V>>>,
    load_lock: Mutex<()>,
    metrics: CacheMetrics,
}

impl<K, V, C> TtlCache<K, V, C>
where
    K: Eq + Hash + Clone + Send + Sync,
    V: Clone + Send + Sync,
    C: Clock,
{
    pub fn new(_name: &'static str, policy: CachePolicy, clock: C) -> Self {
        Self {
            policy,
            clock,
            entries: RwLock::new(HashMap::new()),
            load_lock: Mutex::new(()),
            metrics: CacheMetrics::default(),
        }
    }

    pub async fn lookup_many(&self, keys: &[K]) -> CacheLookup<K, V> {
        let mut seen = HashSet::new();
        let unique: Vec<_> = keys
            .iter()
            .filter(|key| seen.insert((*key).clone()))
            .cloned()
            .collect();
        let now = self.clock.now();
        let entries = self.entries.read().await;
        let mut fresh = HashMap::new();
        let mut stale_found = HashMap::new();
        let mut misses = Vec::new();
        for key in unique {
            match entries.get(&key) {
                Some(entry) if now < entry.expires_at => match &entry.value {
                    CacheValue::Found(value) => {
                        self.metrics.hits.fetch_add(1, Ordering::Relaxed);
                        fresh.insert(key, CacheValue::Found(value.clone()));
                    }
                    CacheValue::NotFound => {
                        self.metrics.negative_hits.fetch_add(1, Ordering::Relaxed);
                        fresh.insert(key, CacheValue::NotFound);
                    }
                },
                Some(entry) => {
                    self.metrics.expired.fetch_add(1, Ordering::Relaxed);
                    self.metrics.misses.fetch_add(1, Ordering::Relaxed);
                    if let (CacheValue::Found(value), Some(until)) =
                        (&entry.value, entry.stale_until)
                    {
                        if now < until {
                            stale_found.insert(key.clone(), value.clone());
                        }
                    }
                    misses.push(key);
                }
                None => {
                    self.metrics.misses.fetch_add(1, Ordering::Relaxed);
                    misses.push(key);
                }
            }
        }
        CacheLookup {
            fresh,
            stale_found,
            misses,
        }
    }

    pub async fn insert_many<I>(&self, values: I)
    where
        I: IntoIterator<Item = (K, CacheValue<V>)>,
    {
        let now = self.clock.now();
        let mut entries = self.entries.write().await;
        entries.retain(|_, entry| now < entry.stale_until.unwrap_or(entry.expires_at));
        for (key, value) in values {
            let ttl = match value {
                CacheValue::Found(_) => self.policy.found_ttl,
                CacheValue::NotFound => self.policy.not_found_ttl,
            };
            let expires_at = now.checked_add(ttl).unwrap_or(now);
            let stale_until = match (&value, self.policy.stale_if_error) {
                (CacheValue::Found(_), Some(stale)) => expires_at.checked_add(stale),
                _ => None,
            };
            entries.insert(
                key,
                CacheEntry {
                    value,
                    inserted_at: now,
                    expires_at,
                    stale_until,
                },
            );
            self.metrics.insertions.fetch_add(1, Ordering::Relaxed);
        }
        while entries.len() > self.policy.max_entries {
            let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, entry)| entry.inserted_at)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            entries.remove(&oldest);
            self.metrics.evictions.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub async fn load_guard(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.load_lock.lock().await
    }

    pub fn record_load(&self) {
        self.metrics.loads.fetch_add(1, Ordering::Relaxed);
    }
    pub fn record_load_error(&self) {
        self.metrics.load_errors.fetch_add(1, Ordering::Relaxed);
    }
    pub fn record_suppressed_load(&self) {
        self.metrics
            .suppressed_loads
            .fetch_add(1, Ordering::Relaxed);
    }
    pub fn record_stale_served(&self, count: usize) {
        self.metrics
            .stale_served
            .fetch_add(count as u64, Ordering::Relaxed);
    }

    pub async fn metrics(&self) -> CacheMetricsSnapshot {
        self.metrics.snapshot(self.entries.read().await.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::cache::ManualClock;

    fn cache(clock: ManualClock, max_entries: usize) -> TtlCache<u32, String, ManualClock> {
        TtlCache::new(
            "test",
            CachePolicy {
                found_ttl: Duration::from_secs(10),
                not_found_ttl: Duration::from_secs(5),
                stale_if_error: Some(Duration::from_secs(20)),
                max_entries,
            },
            clock,
        )
    }

    #[tokio::test]
    async fn found_and_not_found_use_distinct_exact_ttls() {
        let clock = ManualClock::new(Instant::now());
        let cache = cache(clock.clone(), 10);
        cache
            .insert_many([
                (1, CacheValue::Found("one".into())),
                (2, CacheValue::NotFound),
            ])
            .await;
        clock.advance(Duration::from_secs(5));
        let lookup = cache.lookup_many(&[1, 2]).await;
        assert!(lookup.fresh.contains_key(&1));
        assert_eq!(lookup.misses, vec![2]);
        clock.advance(Duration::from_secs(5));
        assert_eq!(cache.lookup_many(&[1]).await.misses, vec![1]);
    }

    #[tokio::test]
    async fn lookup_deduplicates_and_capacity_evicts_oldest() {
        let clock = ManualClock::new(Instant::now());
        let cache = cache(clock.clone(), 2);
        cache
            .insert_many([(1, CacheValue::Found("oldest".into()))])
            .await;
        clock.advance(Duration::from_secs(1));
        cache
            .insert_many([(2, CacheValue::Found("two".into()))])
            .await;
        clock.advance(Duration::from_secs(1));
        cache
            .insert_many([(3, CacheValue::Found("three".into()))])
            .await;
        let lookup = cache.lookup_many(&[1, 2, 3]).await;
        // Key 1 (oldest inserted) is evicted; keys 2 and 3 remain.
        assert!(lookup.fresh.contains_key(&2));
        assert!(lookup.fresh.contains_key(&3));
        assert_eq!(lookup.misses, vec![1]);
        assert_eq!(cache.metrics().await.current_entries, 2);
    }

    #[tokio::test]
    async fn stale_found_is_available_but_not_found_is_not() {
        let clock = ManualClock::new(Instant::now());
        let cache = cache(clock.clone(), 10);
        cache
            .insert_many([
                (1, CacheValue::Found("one".into())),
                (2, CacheValue::NotFound),
            ])
            .await;
        clock.advance(Duration::from_secs(11));
        let lookup = cache.lookup_many(&[1, 2]).await;
        assert_eq!(lookup.stale_found.get(&1).map(String::as_str), Some("one"));
        assert!(!lookup.stale_found.contains_key(&2));
    }
}
