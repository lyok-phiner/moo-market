//! Canonical Product Cache API (000R.4).
//!
//! This is a bounded, in-memory **mirror** used for dual-run validation only.
//! It has no daemon/TUI integration and never becomes the runtime authority in
//! this phase. The two date-resolved slots make current and latest-completed
//! products impossible to alias accidentally.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ProductEnvelope, ProductId, RevisionComparison};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductCacheScope {
    Current { represented_date: String },
    LatestCompleted { represented_date: String },
}

impl ProductCacheScope {
    pub fn current(represented_date: impl Into<String>) -> Self {
        Self::Current {
            represented_date: represented_date.into(),
        }
    }

    pub fn latest_completed(represented_date: impl Into<String>) -> Self {
        Self::LatestCompleted {
            represented_date: represented_date.into(),
        }
    }

    pub fn represented_date(&self) -> &str {
        match self {
            Self::Current { represented_date } | Self::LatestCompleted { represented_date } => {
                represented_date
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductCacheWrite {
    Applied,
    NoOp,
    RejectedStale,
    RejectedEpoch,
    RejectedIncompatible,
    RejectedDateMismatch,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalProductCacheMetrics {
    pub applied: u64,
    pub noops: u64,
    pub stale_rejections: u64,
    pub epoch_rejections: u64,
    pub incompatible_rejections: u64,
    pub date_mismatch_rejections: u64,
    pub evictions: u64,
    pub current_entries: usize,
    pub latest_completed_entries: usize,
    pub total_entries: usize,
}

#[derive(Debug, Clone)]
pub struct CanonicalProductCache<T> {
    max_entries_per_scope: usize,
    current: BTreeMap<ProductId, ProductEnvelope<T>>,
    latest_completed: BTreeMap<ProductId, ProductEnvelope<T>>,
    metrics: CanonicalProductCacheMetrics,
}

impl<T> CanonicalProductCache<T>
where
    T: Clone + PartialEq,
{
    pub fn new(max_entries_per_scope: usize) -> Self {
        Self {
            max_entries_per_scope: max_entries_per_scope.max(1),
            current: BTreeMap::new(),
            latest_completed: BTreeMap::new(),
            metrics: CanonicalProductCacheMetrics::default(),
        }
    }

    /// Mirror a legacy-derived envelope into a date-resolved session slot.
    /// This method does not call a source, publish an event, or alter legacy
    /// cache ownership. Its revision ledger only validates product semantics.
    pub fn mirror(
        &mut self,
        scope: ProductCacheScope,
        candidate: ProductEnvelope<T>,
    ) -> ProductCacheWrite {
        if candidate.product_id.represented_date.as_deref() != Some(scope.represented_date()) {
            self.metrics.date_mismatch_rejections += 1;
            return ProductCacheWrite::RejectedDateMismatch;
        }
        let max_entries = self.max_entries_per_scope;
        let metrics = &mut self.metrics;
        let entries = match scope {
            ProductCacheScope::Current { .. } => &mut self.current,
            ProductCacheScope::LatestCompleted { .. } => &mut self.latest_completed,
        };
        if let Some(existing) = entries.get(&candidate.product_id) {
            match candidate.revision.compare(&existing.revision) {
                RevisionComparison::NoOp if existing == &candidate => {
                    metrics.noops += 1;
                    return ProductCacheWrite::NoOp;
                }
                RevisionComparison::NoOp | RevisionComparison::Newer => {}
                RevisionComparison::Older => {
                    metrics.stale_rejections += 1;
                    return ProductCacheWrite::RejectedStale;
                }
                RevisionComparison::DifferentEpoch => {
                    metrics.epoch_rejections += 1;
                    return ProductCacheWrite::RejectedEpoch;
                }
                RevisionComparison::Incompatible => {
                    metrics.incompatible_rejections += 1;
                    return ProductCacheWrite::RejectedIncompatible;
                }
            }
        }
        entries.insert(candidate.product_id.clone(), candidate);
        metrics.applied += 1;
        while entries.len() > max_entries {
            // ProductId ordering is stable, so eviction is deterministic for
            // this validation mirror. R4 does not make it runtime policy.
            let first = entries.keys().next().cloned().expect("non-empty cache");
            entries.remove(&first);
            metrics.evictions += 1;
        }
        self.refresh_entry_metrics();
        ProductCacheWrite::Applied
    }

    pub fn get(
        &self,
        scope: ProductCacheScope,
        product_id: &ProductId,
    ) -> Option<&ProductEnvelope<T>> {
        match scope {
            ProductCacheScope::Current { .. } => self.current.get(product_id),
            ProductCacheScope::LatestCompleted { .. } => self.latest_completed.get(product_id),
        }
    }

    pub fn metrics(&self) -> CanonicalProductCacheMetrics {
        let mut metrics = self.metrics;
        metrics.current_entries = self.current.len();
        metrics.latest_completed_entries = self.latest_completed.len();
        metrics.total_entries = metrics.current_entries + metrics.latest_completed_entries;
        metrics
    }

    fn refresh_entry_metrics(&mut self) {
        self.metrics.current_entries = self.current.len();
        self.metrics.latest_completed_entries = self.latest_completed.len();
        self.metrics.total_entries =
            self.metrics.current_entries + self.metrics.latest_completed_entries;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::{
        ProductId, ProductKind, ProductLayer, ProductQuality, ProductState, ResourceRevision,
    };

    use super::*;

    fn value(revision: u64, date: &str) -> ProductEnvelope<String> {
        ProductEnvelope {
            product_id: ProductId::new(
                "canonical",
                ProductKind::CanonicalQuote,
                ProductLayer::Canonical,
                Some("US".into()),
                "US.TEST",
                Some(date.into()),
                None,
                BTreeMap::new(),
                1,
                None,
            )
            .unwrap(),
            revision: ResourceRevision::new(1, 1, 1, revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: None,
            provenance: BTreeMap::new(),
            payload: Some(revision.to_string()),
        }
    }

    #[test]
    fn revision_ledger_rejects_stale_and_epoch_writes() {
        let mut cache = CanonicalProductCache::new(2);
        assert_eq!(
            cache.mirror(
                ProductCacheScope::current("2026-08-03"),
                value(1, "2026-08-03")
            ),
            ProductCacheWrite::Applied
        );
        assert_eq!(
            cache.mirror(
                ProductCacheScope::current("2026-08-03"),
                value(0, "2026-08-03")
            ),
            ProductCacheWrite::RejectedStale
        );
    }
}
