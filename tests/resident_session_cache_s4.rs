//! S4 resident current/latest-completed cache contracts.

use moo_domain::{
    ProductEnvelope, ProductId, ProductKind, ProductLayer, ProductQuality, ProductState,
    ResidentCacheWrite, ResidentSessionCache, ResourceRevision,
};
use std::collections::BTreeMap;

fn product(date: &str, revision: u64, payload: &str) -> ProductEnvelope<String> {
    ProductEnvelope {
        product_id: ProductId::new(
            "canonical",
            ProductKind::CanonicalQuote,
            ProductLayer::Canonical,
            Some("US".into()),
            "US.QQQ",
            Some(date.into()),
            None,
            BTreeMap::new(),
            1,
            None,
        )
        .unwrap(),
        revision: ResourceRevision::new(1, 0, 0, revision, Some(revision), 1, None),
        state: ProductState::Ready,
        quality: ProductQuality::default(),
        freshness_label: None,
        provenance: BTreeMap::new(),
        payload: Some(payload.into()),
    }
}

#[test]
fn current_session_cache_is_date_isolated_and_previous_never_masquerades_as_current() {
    let mut cache = ResidentSessionCache::new(4);
    assert_eq!(
        cache.write_current("2026-08-03", product("2026-08-03", 1, "old")),
        ResidentCacheWrite::Applied
    );
    let old_id = product("2026-08-03", 1, "old").product_id;
    assert!(cache.get_current("2026-08-03", &old_id).is_some());
    assert_eq!(
        cache.write_current("2026-08-04", product("2026-08-04", 1, "new")),
        ResidentCacheWrite::Applied
    );
    assert!(cache.get_current("2026-08-03", &old_id).is_none());
    assert_eq!(cache.current_date(), Some("2026-08-04"));
}

#[test]
fn latest_completed_is_explicitly_dated_and_promotes_exactly_once() {
    let mut cache = ResidentSessionCache::new(4);
    cache.write_current("2026-08-03", product("2026-08-03", 1, "close"));
    assert!(cache.promote_current("2026-08-03"));
    assert!(!cache.promote_current("2026-08-03"));
    let id = product("2026-08-03", 1, "close").product_id;
    assert!(cache.get_latest_completed("2026-08-03", &id).is_some());
    assert!(cache.get_latest_completed("2026-08-04", &id).is_none());
    assert_eq!(cache.metrics().promotions, 1);
}

#[test]
fn duplicate_rehydration_is_noop_correction_once_and_cache_is_bounded() {
    let mut cache = ResidentSessionCache::new(1);
    assert_eq!(
        cache.write_current("2026-08-03", product("2026-08-03", 1, "a")),
        ResidentCacheWrite::Applied
    );
    assert_eq!(
        cache.write_current("2026-08-03", product("2026-08-03", 1, "a")),
        ResidentCacheWrite::NoOp
    );
    assert_eq!(
        cache.write_current("2026-08-03", product("2026-08-03", 2, "b")),
        ResidentCacheWrite::Correction
    );
    let mut other = product("2026-08-03", 1, "other");
    other.product_id.subject = "US.SPY".into();
    assert_eq!(
        cache.write_current("2026-08-03", other),
        ResidentCacheWrite::Applied
    );
    let metrics = cache.metrics();
    assert_eq!(metrics.corrections, 1);
    assert_eq!(metrics.current_products, 1);
    assert_eq!(metrics.evictions, 1);
}

#[test]
fn invalid_date_is_rejected_without_fetch_or_state_change() {
    let mut cache = ResidentSessionCache::new(4);
    assert_eq!(
        cache.write_current("2026-08-03", product("2026-08-02", 1, "bad")),
        ResidentCacheWrite::RejectedDate
    );
    assert!(cache.current_date().is_none());
    assert_eq!(cache.metrics().invalid_products, 1);
}
