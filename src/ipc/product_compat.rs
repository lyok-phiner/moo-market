//! 000R.6 Product IPC compatibility adapter.
//!
//! This module deliberately does not alter `IpcRequest`, `IpcResponse`, or
//! their wire encoding. It builds an in-memory Product manifest/bundle beside
//! existing typed bootstrap payloads for opt-in validation and future
//! capability-gated transport work.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use crate::{
    ProductBundleEntry, ProductEnvelope, ProductId, ProductKind, ProductLayer, ProductManifest,
    ProductManifestEntry, ProductQuality, ProductSnapshot, ProductState, ResourceRevision,
    SnapshotBundle, SnapshotKind, WatchlistSnapshot,
};

/// Explicit client-advertised Product bootstrap capability. No legacy client
/// advertises it, so legacy IPC remains the authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProductCapability {
    V1,
}

pub fn negotiate_capability(offered: &[ProductCapability]) -> Option<ProductCapability> {
    offered
        .contains(&ProductCapability::V1)
        .then_some(ProductCapability::V1)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProductCompatibilityMetrics {
    pub negotiations: u64,
    pub accepted_negotiations: u64,
    pub bootstrap_bundles: u64,
    pub bootstrap_payload_bytes: u64,
    pub bootstrap_latency_us_total: u64,
    pub sequence_fence_last: u64,
    pub resyncs: u64,
}

static NEGOTIATIONS: AtomicU64 = AtomicU64::new(0);
static ACCEPTED_NEGOTIATIONS: AtomicU64 = AtomicU64::new(0);
static BOOTSTRAP_BUNDLES: AtomicU64 = AtomicU64::new(0);
static BOOTSTRAP_PAYLOAD_BYTES: AtomicU64 = AtomicU64::new(0);
static BOOTSTRAP_LATENCY_US_TOTAL: AtomicU64 = AtomicU64::new(0);
static SEQUENCE_FENCE_LAST: AtomicU64 = AtomicU64::new(0);
static RESYNCS: AtomicU64 = AtomicU64::new(0);

pub fn compatibility_metrics() -> ProductCompatibilityMetrics {
    ProductCompatibilityMetrics {
        negotiations: NEGOTIATIONS.load(Ordering::Relaxed),
        accepted_negotiations: ACCEPTED_NEGOTIATIONS.load(Ordering::Relaxed),
        bootstrap_bundles: BOOTSTRAP_BUNDLES.load(Ordering::Relaxed),
        bootstrap_payload_bytes: BOOTSTRAP_PAYLOAD_BYTES.load(Ordering::Relaxed),
        bootstrap_latency_us_total: BOOTSTRAP_LATENCY_US_TOTAL.load(Ordering::Relaxed),
        sequence_fence_last: SEQUENCE_FENCE_LAST.load(Ordering::Relaxed),
        resyncs: RESYNCS.load(Ordering::Relaxed),
    }
}

pub fn reset_compatibility_metrics_for_test() {
    for counter in [
        &NEGOTIATIONS,
        &ACCEPTED_NEGOTIATIONS,
        &BOOTSTRAP_BUNDLES,
        &BOOTSTRAP_PAYLOAD_BYTES,
        &BOOTSTRAP_LATENCY_US_TOTAL,
        &SEQUENCE_FENCE_LAST,
        &RESYNCS,
    ] {
        counter.store(0, Ordering::Relaxed);
    }
}

pub fn record_negotiation(offered: &[ProductCapability]) -> Option<ProductCapability> {
    NEGOTIATIONS.fetch_add(1, Ordering::Relaxed);
    let negotiated = negotiate_capability(offered);
    if negotiated.is_some() {
        ACCEPTED_NEGOTIATIONS.fetch_add(1, Ordering::Relaxed);
    }
    negotiated
}

pub fn record_resync() {
    RESYNCS.fetch_add(1, Ordering::Relaxed);
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompatibilityBootstrap {
    pub capability: ProductCapability,
    pub manifest: ProductManifest,
    pub snapshots: SnapshotBundle,
    /// Exact legacy payload retained for dual-run equivalence validation.
    pub typed_membership: WatchlistSnapshot,
    pub estimated_payload_bytes: usize,
}

/// Build a Product bootstrap mirror from the same legacy membership snapshot
/// a typed handler returns. It opens no socket, creates no Interest/lease, and
/// cannot become a daemon cache or IPC response source in R6.
pub fn build_compatibility_bootstrap(
    sequence_fence: u64,
    service_epoch: u64,
    group_name: &str,
    membership: &WatchlistSnapshot,
    symbols: Vec<crate::Security>,
) -> Result<CompatibilityBootstrap, crate::ProductBootstrapError> {
    let started = Instant::now();
    let product_id = ProductId::new(
        "canonical",
        ProductKind::CanonicalMembership,
        ProductLayer::Canonical,
        None,
        format!("group={group_name}"),
        None,
        None,
        BTreeMap::new(),
        1,
        None,
    )
    .map_err(|_| crate::ProductBootstrapError::EmptyInterest)?;
    let revision = ResourceRevision::new(
        service_epoch,
        0,
        0,
        membership.items.len() as u64,
        Some(sequence_fence),
        1,
        None,
    );
    let encoded_payload = serde_json::to_string(membership).unwrap_or_default();
    let estimated_payload_bytes = encoded_payload.len();
    let manifest = ProductManifest::new(
        sequence_fence,
        vec![ProductManifestEntry {
            product_id: product_id.clone(),
            revision: revision.clone(),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            estimated_payload_bytes,
        }],
    )?;
    let payload = format!(
        "membership_group={group_name};symbols={}",
        symbols
            .iter()
            .map(crate::api::helpers::format_symbol)
            .collect::<Vec<_>>()
            .join(",")
    );
    let snapshots = SnapshotBundle::new(
        sequence_fence,
        vec![ProductBundleEntry::Text(ProductSnapshot {
            envelope: ProductEnvelope {
                product_id,
                revision,
                state: ProductState::Ready,
                quality: ProductQuality::default(),
                freshness_label: None,
                provenance: BTreeMap::from([(
                    "adapter".into(),
                    "legacy_configured_membership".into(),
                )]),
                payload: Some(payload),
            },
            snapshot_kind: SnapshotKind::Summary,
            generated_at_unix_ms: 0,
            sequence_fence,
        })],
    )?;
    BOOTSTRAP_BUNDLES.fetch_add(1, Ordering::Relaxed);
    BOOTSTRAP_PAYLOAD_BYTES.fetch_add(estimated_payload_bytes as u64, Ordering::Relaxed);
    BOOTSTRAP_LATENCY_US_TOTAL.fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
    SEQUENCE_FENCE_LAST.store(sequence_fence, Ordering::Relaxed);
    Ok(CompatibilityBootstrap {
        capability: ProductCapability::V1,
        manifest,
        snapshots,
        typed_membership: membership.clone(),
        estimated_payload_bytes,
    })
}
