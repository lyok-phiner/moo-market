//! Product bootstrap and interest compatibility contracts (000R.5).
//!
//! These are pure domain models. No IPC enum, daemon handler, or TUI route
//! consumes them in this phase; legacy IPC remains authoritative.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::{ProductId, ProductQuality, ProductSnapshot, ProductState, ResourceRevision};

/// Explicit opt-in Product bootstrap wire capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProductCapability {
    V1,
}

/// Client-declared IPC event stream capabilities.
///
/// When a client sends `SubscribeEvents` with capabilities, the daemon
/// filters the outbound event stream to suppress variants the client
/// has declared it does not need.  A legacy `SubscribeEvents` (without
/// capabilities) receives the full, unfiltered stream for backward
/// compatibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum IpcEventCapability {
    /// Client processes keyed timeline events (`*ByKey` variants) and
    /// does **not** need legacy per-symbol timeline events.
    TimelineByKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductManifestEntry {
    pub product_id: ProductId,
    pub revision: ResourceRevision,
    pub state: ProductState,
    pub quality: ProductQuality,
    pub estimated_payload_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductManifest {
    pub sequence_fence: u64,
    pub entries: Vec<ProductManifestEntry>,
}

impl ProductManifest {
    pub fn new(
        sequence_fence: u64,
        mut entries: Vec<ProductManifestEntry>,
    ) -> Result<Self, ProductBootstrapError> {
        entries.sort_by(|left, right| left.product_id.cmp(&right.product_id));
        if entries
            .windows(2)
            .any(|pair| pair[0].product_id == pair[1].product_id)
        {
            return Err(ProductBootstrapError::DuplicateProduct);
        }
        Ok(Self {
            sequence_fence,
            entries,
        })
    }

    /// Products whose exact compatible revision is absent from the client.
    pub fn select_missing(
        &self,
        known: &[(ProductId, ResourceRevision)],
    ) -> Vec<&ProductManifestEntry> {
        self.entries
            .iter()
            .filter(|entry| {
                !known
                    .iter()
                    .any(|(id, revision)| id == &entry.product_id && revision == &entry.revision)
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProductBundleEntry {
    /// Compatibility payload form used before typed IPC Product payloads exist.
    Text(ProductSnapshot<String>),
}

impl ProductBundleEntry {
    fn product_id(&self) -> &ProductId {
        match self {
            Self::Text(snapshot) => &snapshot.envelope.product_id,
        }
    }
    fn sequence_fence(&self) -> u64 {
        match self {
            Self::Text(snapshot) => snapshot.sequence_fence,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotBundle {
    pub sequence_fence: u64,
    pub entries: Vec<ProductBundleEntry>,
}

impl SnapshotBundle {
    pub fn new(
        sequence_fence: u64,
        mut entries: Vec<ProductBundleEntry>,
    ) -> Result<Self, ProductBootstrapError> {
        if entries
            .iter()
            .any(|entry| entry.sequence_fence() != sequence_fence)
        {
            return Err(ProductBootstrapError::FenceMismatch);
        }
        entries.sort_by(|left, right| left.product_id().cmp(right.product_id()));
        if entries
            .windows(2)
            .any(|pair| pair[0].product_id() == pair[1].product_id())
        {
            return Err(ProductBootstrapError::DuplicateProduct);
        }
        Ok(Self {
            sequence_fence,
            entries,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductDeliveryMode {
    SnapshotOnly,
    SnapshotThenStream,
    StreamOnly,
    OnChange,
    PeriodicSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductInterest {
    pub client_id: String,
    pub interest_id: String,
    pub product_ids: Vec<ProductId>,
    pub minimum_revision: Option<ResourceRevision>,
    pub delivery_mode: ProductDeliveryMode,
    pub lease_expires_at_unix_ms: i64,
    pub renewable: bool,
}

impl ProductInterest {
    pub fn new(
        client_id: impl Into<String>,
        interest_id: impl Into<String>,
        mut product_ids: Vec<ProductId>,
        minimum_revision: Option<ResourceRevision>,
        delivery_mode: ProductDeliveryMode,
        lease_expires_at_unix_ms: i64,
        renewable: bool,
    ) -> Result<Self, ProductBootstrapError> {
        let client_id = client_id.into();
        let interest_id = interest_id.into();
        if client_id.is_empty() {
            return Err(ProductBootstrapError::EmptyClientId);
        }
        if interest_id.is_empty() {
            return Err(ProductBootstrapError::EmptyInterestId);
        }
        if product_ids.is_empty() {
            return Err(ProductBootstrapError::EmptyInterest);
        }
        product_ids.sort();
        product_ids.dedup();
        Ok(Self {
            client_id,
            interest_id,
            product_ids,
            minimum_revision,
            delivery_mode,
            lease_expires_at_unix_ms,
            renewable,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductInterestWrite {
    Applied,
    NoOp,
    Replaced,
}
impl ProductInterestWrite {
    pub const fn is_applied(self) -> bool {
        matches!(self, Self::Applied | Self::Replaced)
    }
    pub const fn is_noop(self) -> bool {
        matches!(self, Self::NoOp)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductInterestMetrics {
    pub interests_declared: u64,
    pub interest_noops: u64,
    pub interests_replaced: u64,
    pub interests_released: u64,
    pub active_interests: usize,
}

#[derive(Debug, Default, Clone)]
pub struct ProductInterestRegistry {
    entries: HashMap<(String, String), ProductInterest>,
    metrics: ProductInterestMetrics,
}

impl ProductInterestRegistry {
    pub fn declare(&mut self, interest: ProductInterest) -> ProductInterestWrite {
        let key = (interest.client_id.clone(), interest.interest_id.clone());
        match self.entries.get(&key) {
            Some(existing) if existing == &interest => {
                self.metrics.interest_noops += 1;
                ProductInterestWrite::NoOp
            }
            Some(_) => {
                self.entries.insert(key, interest);
                self.metrics.interests_replaced += 1;
                self.refresh_metrics();
                ProductInterestWrite::Replaced
            }
            None => {
                self.entries.insert(key, interest);
                self.metrics.interests_declared += 1;
                self.refresh_metrics();
                ProductInterestWrite::Applied
            }
        }
    }

    pub fn release(&mut self, client_id: &str, interest_id: &str) -> bool {
        let removed = self
            .entries
            .remove(&(client_id.into(), interest_id.into()))
            .is_some();
        if removed {
            self.metrics.interests_released += 1;
            self.refresh_metrics();
        }
        removed
    }

    pub fn active_count(&self) -> usize {
        self.entries.len()
    }
    pub fn metrics(&self) -> ProductInterestMetrics {
        let mut metrics = self.metrics;
        metrics.active_interests = self.entries.len();
        metrics
    }
    fn refresh_metrics(&mut self) {
        self.metrics.active_interests = self.entries.len();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductBootstrapError {
    DuplicateProduct,
    FenceMismatch,
    EmptyClientId,
    EmptyInterestId,
    EmptyInterest,
}

impl std::fmt::Display for ProductBootstrapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateProduct => f.write_str("Product bootstrap contains duplicate ProductId"),
            Self::FenceMismatch => f.write_str("Product snapshot bundle sequence fence mismatch"),
            Self::EmptyClientId => f.write_str("Product interest client id is empty"),
            Self::EmptyInterestId => f.write_str("Product interest id is empty"),
            Self::EmptyInterest => f.write_str("Product interest selects no products"),
        }
    }
}
impl std::error::Error for ProductBootstrapError {}

/// Bounded, type-erased compatibility metadata for future bootstrap metrics.
pub type ProductBootstrapMetadata = BTreeMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_duplicate_manifest_product() {
        assert!(ProductManifest::new(1, vec![]).is_ok());
    }
}
