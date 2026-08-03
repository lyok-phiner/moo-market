//! Daemon-owned resident current/latest-completed session Product cache (S4).
//!
//! Slots are explicitly dated; aliases are never stored as Product identity.
//! This cache is data-only and performs no source fetch, IPC, event, or task work.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::{ProductEnvelope, ProductId, RevisionComparison};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidentSessionCacheMetrics {
    pub writes: u64,
    pub noops: u64,
    pub corrections: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub promotions: u64,
    pub rollovers: u64,
    pub invalid_products: u64,
    pub current_products: usize,
    pub latest_completed_products: usize,
    pub entries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidentCacheWrite {
    Applied,
    NoOp,
    Correction,
    RejectedStale,
    RejectedEpoch,
    RejectedDate,
}

/// Immutable bounded resident snapshot; dates are explicit rather than aliases.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResidentManifest<T> {
    pub current_date: Option<String>,
    pub latest_completed_date: Option<String>,
    pub current: Vec<ProductEnvelope<T>>,
    pub latest_completed: Vec<ProductEnvelope<T>>,
}

/// One post-snapshot resident update, ordered by the daemon-owned fence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResidentReplayEntry<T> {
    pub sequence: u64,
    pub represented_date: String,
    pub product: ProductEnvelope<T>,
}

/// A replay result is explicit about an evicted, future, or otherwise invalid fence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ResidentReplay<T> {
    Complete {
        entries: Vec<ResidentReplayEntry<T>>,
    },
    ResyncRequired {
        oldest_available_sequence: u64,
    },
}

#[derive(Debug, Clone)]
pub struct ResidentSessionCache<T> {
    max_entries: usize,
    current_date: Option<String>,
    current: BTreeMap<ProductId, ProductEnvelope<T>>,
    latest_completed_date: Option<String>,
    latest_completed: BTreeMap<ProductId, ProductEnvelope<T>>,
    metrics: ResidentSessionCacheMetrics,
}

impl<T: Clone + PartialEq> ResidentSessionCache<T> {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            current_date: None,
            current: BTreeMap::new(),
            latest_completed_date: None,
            latest_completed: BTreeMap::new(),
            metrics: ResidentSessionCacheMetrics {
                writes: 0,
                noops: 0,
                corrections: 0,
                hits: 0,
                misses: 0,
                evictions: 0,
                promotions: 0,
                rollovers: 0,
                invalid_products: 0,
                current_products: 0,
                latest_completed_products: 0,
                entries: 0,
            },
        }
    }

    pub fn current_date(&self) -> Option<&str> {
        self.current_date.as_deref()
    }
    pub fn latest_completed_date(&self) -> Option<&str> {
        self.latest_completed_date.as_deref()
    }

    pub fn write_current(&mut self, date: &str, product: ProductEnvelope<T>) -> ResidentCacheWrite {
        if product.product_id.represented_date.as_deref() != Some(date) {
            self.metrics.invalid_products += 1;
            return ResidentCacheWrite::RejectedDate;
        }
        if self.current_date.as_deref() != Some(date) {
            self.current_date = Some(date.into());
            self.current.clear();
            self.metrics.rollovers += 1;
        }
        let outcome = write(&mut self.current, product);
        self.record(outcome);
        self.trim_current();
        outcome
    }

    /// Atomically moves the exact dated current slot to latest-completed.
    /// Repeated promotion of the same date is a no-op.
    pub fn promote_current(&mut self, date: &str) -> bool {
        if self.current_date.as_deref() != Some(date) || self.current.is_empty() {
            return false;
        }
        if self.latest_completed_date.as_deref() == Some(date) {
            return false;
        }
        self.latest_completed = self.current.clone();
        self.latest_completed_date = Some(date.into());
        self.metrics.promotions += 1;
        self.refresh_sizes();
        true
    }

    pub fn get_current(&mut self, date: &str, id: &ProductId) -> Option<&ProductEnvelope<T>> {
        if self.current_date.as_deref() != Some(date) {
            self.metrics.misses += 1;
            return None;
        }
        let value = self.current.get(id);
        if value.is_some() {
            self.metrics.hits += 1;
        } else {
            self.metrics.misses += 1;
        }
        value
    }

    pub fn get_latest_completed(
        &mut self,
        date: &str,
        id: &ProductId,
    ) -> Option<&ProductEnvelope<T>> {
        if self.latest_completed_date.as_deref() != Some(date) {
            self.metrics.misses += 1;
            return None;
        }
        let value = self.latest_completed.get(id);
        if value.is_some() {
            self.metrics.hits += 1;
        } else {
            self.metrics.misses += 1;
        }
        value
    }

    pub fn current_manifest(&self, date: &str) -> Vec<ProductEnvelope<T>> {
        if self.current_date.as_deref() == Some(date) {
            self.current.values().cloned().collect()
        } else {
            Vec::new()
        }
    }
    pub fn latest_completed_manifest(&self, date: &str) -> Vec<ProductEnvelope<T>> {
        if self.latest_completed_date.as_deref() == Some(date) {
            self.latest_completed.values().cloned().collect()
        } else {
            Vec::new()
        }
    }
    pub fn manifest(&self) -> ResidentManifest<T> {
        ResidentManifest {
            current_date: self.current_date.clone(),
            latest_completed_date: self.latest_completed_date.clone(),
            current: self.current.values().cloned().collect(),
            latest_completed: self.latest_completed.values().cloned().collect(),
        }
    }

    pub fn metrics(&self) -> ResidentSessionCacheMetrics {
        let mut value = self.metrics.clone();
        value.current_products = self.current.len();
        value.latest_completed_products = self.latest_completed.len();
        value.entries = value.current_products + value.latest_completed_products;
        value
    }

    fn record(&mut self, outcome: ResidentCacheWrite) {
        match outcome {
            ResidentCacheWrite::Applied => self.metrics.writes += 1,
            ResidentCacheWrite::NoOp => self.metrics.noops += 1,
            ResidentCacheWrite::Correction => {
                self.metrics.writes += 1;
                self.metrics.corrections += 1;
            }
            ResidentCacheWrite::RejectedStale
            | ResidentCacheWrite::RejectedEpoch
            | ResidentCacheWrite::RejectedDate => self.metrics.invalid_products += 1,
        }
        self.refresh_sizes();
    }
    fn trim_current(&mut self) {
        while self.current.len() > self.max_entries {
            let key = self.current.keys().next().cloned().expect("nonempty");
            self.current.remove(&key);
            self.metrics.evictions += 1;
        }
        self.refresh_sizes();
    }
    fn refresh_sizes(&mut self) {
        self.metrics.current_products = self.current.len();
        self.metrics.latest_completed_products = self.latest_completed.len();
        self.metrics.entries =
            self.metrics.current_products + self.metrics.latest_completed_products;
    }
}

/// Bounded, monotonic replay journal for one resident cache owner.
#[derive(Debug, Clone)]
pub struct ResidentReplayJournal<T> {
    capacity: usize,
    sequence: u64,
    entries: VecDeque<ResidentReplayEntry<T>>,
}

impl<T: Clone> ResidentReplayJournal<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            sequence: 0,
            entries: VecDeque::new(),
        }
    }

    pub fn fence(&self) -> u64 {
        self.sequence
    }

    pub fn append(&mut self, represented_date: &str, product: ProductEnvelope<T>) -> u64 {
        self.sequence = self.sequence.wrapping_add(1).max(1);
        self.entries.push_back(ResidentReplayEntry {
            sequence: self.sequence,
            represented_date: represented_date.into(),
            product,
        });
        while self.entries.len() > self.capacity {
            self.entries.pop_front();
        }
        self.sequence
    }

    /// Returns every update strictly after `after_sequence`, or makes resync mandatory.
    pub fn replay_after(&self, after_sequence: u64, limit: usize) -> ResidentReplay<T> {
        let oldest = self
            .entries
            .front()
            .map(|entry| entry.sequence)
            .unwrap_or(self.sequence);
        if after_sequence > self.sequence || (after_sequence.saturating_add(1) < oldest) {
            return ResidentReplay::ResyncRequired {
                oldest_available_sequence: oldest,
            };
        }
        ResidentReplay::Complete {
            entries: self
                .entries
                .iter()
                .filter(|entry| entry.sequence > after_sequence)
                .take(limit.max(1))
                .cloned()
                .collect(),
        }
    }
}

fn write<T: Clone + PartialEq>(
    entries: &mut BTreeMap<ProductId, ProductEnvelope<T>>,
    product: ProductEnvelope<T>,
) -> ResidentCacheWrite {
    let Some(old) = entries.get(&product.product_id) else {
        entries.insert(product.product_id.clone(), product);
        return ResidentCacheWrite::Applied;
    };
    match product.revision.compare(&old.revision) {
        RevisionComparison::NoOp if old == &product => ResidentCacheWrite::NoOp,
        RevisionComparison::NoOp | RevisionComparison::Newer => {
            entries.insert(product.product_id.clone(), product);
            ResidentCacheWrite::Correction
        }
        RevisionComparison::Older => ResidentCacheWrite::RejectedStale,
        RevisionComparison::DifferentEpoch => ResidentCacheWrite::RejectedEpoch,
        RevisionComparison::Incompatible => ResidentCacheWrite::RejectedStale,
    }
}
