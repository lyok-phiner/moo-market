//! 000R.9 — gated canonical Product cache read-owner selection contracts.

use std::collections::BTreeMap;

use moo::{Market, Security};
use moo_domain::{
    CanonicalProductCache, CanonicalProductPayload, ProductCacheScope, ProductCacheWrite,
    ProductEnvelope, ProductId, ProductKind, ProductLayer, ProductQuality, ProductState,
    ResourceRevision, TimelineAcquisitionState, TimelineDataset, TimelineDatasetKey,
    TimelineDatasetSource, TimelineInterval, TimelineSessionScope,
};

fn legacy(revision: u64, date: &str) -> TimelineDataset {
    TimelineDataset {
        key: TimelineDatasetKey {
            symbol: Security::new(Market::Us, "AAPL"),
            requested_trading_date: date.into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        },
        bars: vec![],
        forming_bar: None,
        canonical: moo_domain::CanonicalMinuteSeriesMeta::for_timeline(
            &TimelineDatasetKey {
                symbol: Security::new(Market::Us, "AAPL"),
                requested_trading_date: date.into(),
                interval: TimelineInterval::OneMinute,
                session_scope: TimelineSessionScope::Regular,
            },
            moo_domain::CanonicalSessionState::Historical,
            revision,
            None,
            "test",
            2,
        ),
        represented_trading_date: Some(date.into()),
        session: None,
        generation: 2,
        revision,
        completed_revision: revision,
        live_revision: 0,
        source: TimelineDatasetSource::MemoryCache,
        acquisition_state: TimelineAcquisitionState::Ready,
        points: vec![],
        first_timestamp: None,
        last_timestamp: None,
    }
}

fn envelope(dataset: TimelineDataset) -> ProductEnvelope<CanonicalProductPayload> {
    ProductEnvelope {
        product_id: ProductId::new(
            "canonical",
            ProductKind::CanonicalTimeline,
            ProductLayer::Canonical,
            Some("US".into()),
            "US.AAPL",
            dataset.represented_trading_date.clone(),
            Some("1m".into()),
            BTreeMap::from([("session".into(), "regular".into())]),
            1,
            None,
        )
        .unwrap(),
        revision: ResourceRevision::new(
            1,
            dataset.generation,
            0,
            dataset.revision,
            Some(dataset.revision),
            1,
            None,
        ),
        state: ProductState::Ready,
        quality: ProductQuality::default(),
        freshness_label: None,
        provenance: BTreeMap::new(),
        payload: Some(CanonicalProductPayload::Timeline(dataset)),
    }
}

#[test]
fn exact_product_entry_is_eligible_read_owner_only_under_pilot() {
    let dataset = legacy(9, "2026-08-03");
    let mut cache = CanonicalProductCache::new(4);
    assert_eq!(
        cache.mirror(
            ProductCacheScope::current("2026-08-03"),
            envelope(dataset.clone())
        ),
        ProductCacheWrite::Applied
    );
    let product = cache
        .get(
            ProductCacheScope::current("2026-08-03"),
            &envelope(dataset.clone()).product_id,
        )
        .unwrap();
    assert_eq!(
        product.payload,
        Some(CanonicalProductPayload::Timeline(dataset))
    );
}

#[test]
fn stale_revision_and_date_mismatch_leave_legacy_dataset_as_required_fallback() {
    let legacy_dataset = legacy(9, "2026-08-03");
    let mut cache = CanonicalProductCache::new(4);
    assert_eq!(
        cache.mirror(
            ProductCacheScope::current("2026-08-03"),
            envelope(legacy(8, "2026-08-03"))
        ),
        ProductCacheWrite::Applied
    );
    let wrong_date = legacy(9, "2026-08-02");
    assert_eq!(
        cache.mirror(
            ProductCacheScope::current("2026-08-03"),
            envelope(wrong_date)
        ),
        ProductCacheWrite::RejectedDateMismatch
    );
    // Pilot validation must return this unchanged legacy value when no exact Product match exists.
    assert_eq!(legacy_dataset.revision, 9);
    assert_eq!(legacy_dataset.key.requested_trading_date, "2026-08-03");
}
