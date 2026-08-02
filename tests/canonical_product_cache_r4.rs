//! 000R.4 — strict dual-run Canonical Product Cache API contracts.

use std::collections::BTreeMap;

use moo_domain::{
    CanonicalProductCache, ProductCacheScope, ProductCacheWrite, ProductEnvelope, ProductId,
    ProductKind, ProductLayer, ProductQuality, ProductState, ResourceRevision,
};

fn envelope(revision: u64) -> ProductEnvelope<String> {
    ProductEnvelope {
        product_id: ProductId::new(
            "canonical",
            ProductKind::CanonicalQuote,
            ProductLayer::Canonical,
            Some("US".into()),
            "US.AAPL",
            Some("2026-08-03".into()),
            None,
            BTreeMap::new(),
            1,
            None,
        )
        .unwrap(),
        revision: ResourceRevision::new(1, 1, 1, revision, Some(revision), 1, None),
        state: ProductState::Ready,
        quality: ProductQuality::default(),
        freshness_label: None,
        provenance: BTreeMap::new(),
        payload: Some(format!("quote-{revision}")),
    }
}

#[test]
fn mirrored_product_cache_has_revision_ledger_and_rejects_stale_writes() {
    let mut cache = CanonicalProductCache::<String>::new(4);
    let first = envelope(1);
    assert_eq!(
        cache.mirror(ProductCacheScope::current("2026-08-03"), first.clone()),
        ProductCacheWrite::Applied
    );
    assert_eq!(
        cache.mirror(ProductCacheScope::current("2026-08-03"), first.clone()),
        ProductCacheWrite::NoOp
    );
    assert_eq!(
        cache.mirror(ProductCacheScope::current("2026-08-03"), envelope(0)),
        ProductCacheWrite::RejectedStale
    );
    assert_eq!(
        cache.mirror(ProductCacheScope::current("2026-08-03"), envelope(2)),
        ProductCacheWrite::Applied
    );
    assert_eq!(
        cache
            .get(ProductCacheScope::current("2026-08-03"), &first.product_id)
            .unwrap()
            .payload,
        Some("quote-2".into())
    );
    let metrics = cache.metrics();
    assert_eq!(metrics.applied, 2);
    assert_eq!(metrics.noops, 1);
    assert_eq!(metrics.stale_rejections, 1);
}

#[test]
fn current_and_latest_completed_session_products_are_date_isolated_and_bounded() {
    let mut cache = CanonicalProductCache::<String>::new(1);
    let first = envelope(1);
    let mut latest = envelope(1);
    latest.product_id.represented_date = Some("2026-08-02".into());
    assert_eq!(
        cache.mirror(ProductCacheScope::current("2026-08-03"), first.clone()),
        ProductCacheWrite::Applied
    );
    assert_eq!(
        cache.mirror(
            ProductCacheScope::latest_completed("2026-08-02"),
            latest.clone()
        ),
        ProductCacheWrite::Applied
    );
    assert!(cache
        .get(ProductCacheScope::current("2026-08-03"), &first.product_id)
        .is_some());
    assert!(cache
        .get(
            ProductCacheScope::latest_completed("2026-08-02"),
            &latest.product_id
        )
        .is_some());
    assert!(cache
        .get(ProductCacheScope::current("2026-08-03"), &latest.product_id)
        .is_none());
    assert_eq!(cache.metrics().current_entries, 1);
    assert_eq!(cache.metrics().latest_completed_entries, 1);
}

#[test]
fn session_scope_date_mismatch_is_rejected_without_mutating_mirror() {
    let mut cache = CanonicalProductCache::<String>::new(2);
    let product = envelope(1);
    assert_eq!(
        cache.mirror(ProductCacheScope::latest_completed("2026-08-02"), product),
        ProductCacheWrite::RejectedDateMismatch
    );
    assert_eq!(cache.metrics().total_entries, 0);
}
