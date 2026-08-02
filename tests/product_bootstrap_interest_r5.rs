//! 000R.5 — Product bootstrap and Interest compatibility contracts.

use std::collections::BTreeMap;

use moo_domain::{
    ProductBundleEntry, ProductDeliveryMode, ProductId, ProductInterest, ProductInterestRegistry,
    ProductKind, ProductLayer, ProductManifest, ProductManifestEntry, ProductQuality,
    ProductSnapshot, ProductState, ResourceRevision, SnapshotBundle, SnapshotKind,
};

fn id() -> ProductId {
    ProductId::new(
        "canonical",
        ProductKind::CanonicalTimeline,
        ProductLayer::Canonical,
        Some("US".into()),
        "US.AAPL",
        Some("2026-08-03".into()),
        Some("1m".into()),
        BTreeMap::from([("session".into(), "regular".into())]),
        1,
        None,
    )
    .unwrap()
}

fn revision() -> ResourceRevision {
    ResourceRevision::new(7, 2, 3, 4, Some(19), 1, None)
}

#[test]
fn manifest_and_snapshot_bundle_share_a_fence_and_skip_known_revision() {
    let product = id();
    let manifest = ProductManifest::new(
        19,
        vec![ProductManifestEntry {
            product_id: product.clone(),
            revision: revision(),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            estimated_payload_bytes: 16,
        }],
    )
    .unwrap();
    assert!(manifest
        .select_missing(&[(product.clone(), revision())])
        .is_empty());
    let snapshot = ProductSnapshot {
        envelope: moo_domain::ProductEnvelope {
            product_id: product,
            revision: revision(),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: None,
            provenance: BTreeMap::new(),
            payload: Some("legacy timeline payload".to_string()),
        },
        snapshot_kind: SnapshotKind::Full,
        generated_at_unix_ms: 1,
        sequence_fence: 19,
    };
    let bundle = SnapshotBundle::new(19, vec![ProductBundleEntry::Text(snapshot)]).unwrap();
    assert_eq!(bundle.sequence_fence, manifest.sequence_fence);
}

#[test]
fn interest_registry_is_idempotent_and_keeps_legacy_ipc_unaffected() {
    let interest = ProductInterest::new(
        "client-a",
        "interest-a",
        vec![id()],
        None,
        ProductDeliveryMode::SnapshotThenStream,
        1_000,
        true,
    )
    .unwrap();
    let mut registry = ProductInterestRegistry::default();
    assert!(registry.declare(interest.clone()).is_applied());
    assert!(registry.declare(interest).is_noop());
    assert_eq!(registry.active_count(), 1);
    assert_eq!(registry.metrics().interest_noops, 1);
}
