use std::{
    collections::HashMap,
    future::Future,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use tokio::{
    sync::{Mutex, RwLock},
    time::Instant,
};

use crate::{IndustryDetailResult, MooError};

pub const INDUSTRY_DETAIL_CACHE_TTL: Duration = Duration::from_secs(7);
pub const INDUSTRY_DETAIL_STALE_TTL: Duration = Duration::from_secs(60 * 60);
pub const INDUSTRY_DETAIL_CACHE_MAX_ENTRIES: usize = 32;

#[derive(Debug, Clone)]
struct Entry {
    result: IndustryDetailResult,
    expires_at: Instant,
    stale_until: Instant,
    last_accessed: u64,
    revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndustryDetailCacheState {
    Fresh,
    Expired,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndustryDetailCacheOutcome {
    pub state: IndustryDetailCacheState,
    pub coalesced: bool,
}

pub struct IndustryDetailCache {
    entries: RwLock<HashMap<String, Entry>>,
    key_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    sequence: AtomicU64,
    ttl: Duration,
    stale_ttl: Duration,
    max_entries: usize,
}

impl Default for IndustryDetailCache {
    fn default() -> Self {
        Self::new(
            INDUSTRY_DETAIL_CACHE_TTL,
            INDUSTRY_DETAIL_STALE_TTL,
            INDUSTRY_DETAIL_CACHE_MAX_ENTRIES,
        )
    }
}

impl IndustryDetailCache {
    pub fn new(ttl: Duration, stale_ttl: Duration, max_entries: usize) -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            key_locks: Mutex::new(HashMap::new()),
            sequence: AtomicU64::new(0),
            ttl,
            stale_ttl,
            max_entries: max_entries.max(1),
        }
    }

    pub async fn get_or_load<F, Fut>(
        &self,
        industry_code: &str,
        force_refresh: bool,
        connection_generation: u64,
        loader: F,
    ) -> Result<(IndustryDetailResult, IndustryDetailCacheOutcome), MooError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<IndustryDetailResult, MooError>>,
    {
        let started_revision = self.entry_revision(industry_code).await;
        if !force_refresh {
            if let Some(result) = self.fresh(industry_code, connection_generation).await {
                return Ok((
                    result,
                    IndustryDetailCacheOutcome {
                        state: IndustryDetailCacheState::Fresh,
                        coalesced: false,
                    },
                ));
            }
        }
        let key_lock = self.key_lock(industry_code).await;
        let _guard = key_lock.lock().await;
        let current_revision = self.entry_revision(industry_code).await;
        if current_revision > started_revision {
            if let Some(result) = self.usable(industry_code, connection_generation).await {
                return Ok((
                    result,
                    IndustryDetailCacheOutcome {
                        state: IndustryDetailCacheState::Fresh,
                        coalesced: true,
                    },
                ));
            }
        }
        if !force_refresh {
            if let Some(result) = self.fresh(industry_code, connection_generation).await {
                return Ok((
                    result,
                    IndustryDetailCacheOutcome {
                        state: IndustryDetailCacheState::Fresh,
                        coalesced: true,
                    },
                ));
            }
        }
        let prior_state = self.state(industry_code).await;
        match loader().await {
            Ok(mut result) => {
                result.stale = false;
                result.refresh_error = None;
                result.cache_hit = false;
                result.connection_generation = connection_generation;
                self.insert(industry_code.to_string(), result.clone()).await;
                Ok((
                    result,
                    IndustryDetailCacheOutcome {
                        state: prior_state,
                        coalesced: false,
                    },
                ))
            }
            Err(error) => {
                if let Some(mut stale) = self.stale(industry_code, connection_generation).await {
                    stale.stale = true;
                    stale.refresh_error = Some(bounded_error(&error.to_string()));
                    stale.cache_hit = true;
                    Ok((
                        stale,
                        IndustryDetailCacheOutcome {
                            state: IndustryDetailCacheState::Expired,
                            coalesced: false,
                        },
                    ))
                } else {
                    Err(error)
                }
            }
        }
    }

    async fn key_lock(&self, code: &str) -> Arc<Mutex<()>> {
        self.key_locks
            .lock()
            .await
            .entry(code.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    async fn entry_revision(&self, code: &str) -> u64 {
        self.entries
            .read()
            .await
            .get(code)
            .map_or(0, |entry| entry.revision)
    }

    async fn state(&self, code: &str) -> IndustryDetailCacheState {
        let now = Instant::now();
        match self.entries.read().await.get(code) {
            Some(entry) if now < entry.expires_at => IndustryDetailCacheState::Fresh,
            Some(entry) if now < entry.stale_until => IndustryDetailCacheState::Expired,
            _ => IndustryDetailCacheState::Missing,
        }
    }

    async fn fresh(&self, code: &str, connection_generation: u64) -> Option<IndustryDetailResult> {
        let now = Instant::now();
        let mut entries = self.entries.write().await;
        let entry = entries.get_mut(code)?;
        if now >= entry.expires_at {
            return None;
        }
        entry.last_accessed = self.next_sequence();
        let mut result = entry.result.clone();
        result.stale = false;
        result.refresh_error = None;
        result.cache_hit = true;
        result.connection_generation = connection_generation;
        Some(result)
    }

    async fn usable(&self, code: &str, connection_generation: u64) -> Option<IndustryDetailResult> {
        let now = Instant::now();
        let mut entries = self.entries.write().await;
        let entry = entries.get_mut(code)?;
        if now >= entry.stale_until {
            return None;
        }
        entry.last_accessed = self.next_sequence();
        let mut result = entry.result.clone();
        result.cache_hit = true;
        result.connection_generation = connection_generation;
        Some(result)
    }

    async fn stale(&self, code: &str, connection_generation: u64) -> Option<IndustryDetailResult> {
        let now = Instant::now();
        let mut entries = self.entries.write().await;
        let entry = entries.get_mut(code)?;
        if now >= entry.stale_until {
            return None;
        }
        entry.last_accessed = self.next_sequence();
        let mut result = entry.result.clone();
        result.connection_generation = connection_generation;
        Some(result)
    }

    async fn insert(&self, code: String, result: IndustryDetailResult) {
        let now = Instant::now();
        let sequence = self.next_sequence();
        let mut entries = self.entries.write().await;
        entries.retain(|_, entry| now < entry.stale_until);
        entries.insert(
            code,
            Entry {
                result,
                expires_at: now + self.ttl,
                stale_until: now + self.ttl + self.stale_ttl,
                last_accessed: sequence,
                revision: sequence,
            },
        );
        while entries.len() > self.max_entries {
            let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_accessed)
                .map(|(code, _)| code.clone())
            else {
                break;
            };
            entries.remove(&oldest);
        }
    }

    fn next_sequence(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed) + 1
    }

    #[cfg(test)]
    pub async fn len(&self) -> usize {
        self.entries.read().await.len()
    }

    #[cfg(test)]
    pub async fn contains(&self, code: &str) -> bool {
        self.entries.read().await.contains_key(code)
    }
}

#[cfg(test)]
#[path = "industry_detail_cache_tests.rs"]
mod tests;

fn bounded_error(message: &str) -> String {
    const MAX: usize = 160;
    if message.chars().count() <= MAX {
        message.to_string()
    } else {
        message.chars().take(MAX).collect()
    }
}
