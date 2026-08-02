//! Daemon-owned resident current/latest-completed session Product cache (S4).
//!
//! Slots are explicitly dated; aliases are never stored as Product identity.
//! This cache is data-only and performs no source fetch, IPC, event, or task work.

use std::collections::BTreeMap;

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
        (self.current_date.as_deref() == Some(date))
            .then(|| self.current.values().cloned().collect())
            .unwrap_or_default()
    }
    pub fn latest_completed_manifest(&self, date: &str) -> Vec<ProductEnvelope<T>> {
        (self.latest_completed_date.as_deref() == Some(date))
            .then(|| self.latest_completed.values().cloned().collect())
            .unwrap_or_default()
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
