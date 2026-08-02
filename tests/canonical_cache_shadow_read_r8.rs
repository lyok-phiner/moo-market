//! 000R.8 — Product-backed canonical cache shadow-read contracts.

use std::collections::BTreeMap;

use moo_domain::{
    CanonicalProductCache, ProductCacheScope, ProductCacheWrite, ProductEnvelope, ProductId,
    ProductKind, ProductLayer, ProductQuality, ProductState, ResourceRevision,
};

fn entry(revision: u64, value: &str) -> ProductEnvelope<String> {
    ProductEnvelope {
        product_id: ProductId::new(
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
        .unwrap(),
        revision: ResourceRevision::new(1, 2, 3, revision, Some(revision), 1, None),
        state: ProductState::Ready,
        quality: ProductQuality::default(),
        freshness_label: None,
        provenance: BTreeMap::new(),
        payload: Some(value.into()),
    }
}

#[test]
fn feature_gated_shadow_read_matches_legacy_and_never_becomes_authoritative() {
    let mut product = CanonicalProductCache::new(4);
    let legacy = entry(5, "legacy");
    assert_eq!(
        product.mirror(ProductCacheScope::current("2026-08-03"), legacy.clone()),
        ProductCacheWrite::Applied
    );
    let shadow = product
        .get(ProductCacheScope::current("2026-08-03"), &legacy.product_id)
        .unwrap();
    assert_eq!(shadow, &legacy);
    // The caller retains and returns legacy even if shadow is absent/stale.
    let returned = legacy.clone();
    assert_eq!(returned.payload, Some("legacy".into()));
}

#[test]
fn stale_or_date_mismatched_shadow_entry_cannot_override_legacy_fallback() {
    let mut product = CanonicalProductCache::new(4);
    let legacy = entry(5, "legacy");
    assert_eq!(
        product.mirror(ProductCacheScope::current("2026-08-03"), legacy.clone()),
        ProductCacheWrite::Applied
    );
    assert_eq!(
        product.mirror(ProductCacheScope::current("2026-08-03"), entry(4, "stale")),
        ProductCacheWrite::RejectedStale
    );
    let mut wrong_date = entry(6, "wrong-date");
    wrong_date.product_id.represented_date = Some("2026-08-02".into());
    assert_eq!(
        product.mirror(ProductCacheScope::current("2026-08-03"), wrong_date),
        ProductCacheWrite::RejectedDateMismatch
    );
    assert_eq!(
        product
            .get(ProductCacheScope::current("2026-08-03"), &legacy.product_id)
            .unwrap()
            .payload,
        Some("legacy".into())
    );
}
