use super::service_product_cache_mirror::{read_owner_selection, ReadOwnerSelection};

fn dataset(revision: u64, date: &str) -> moo_domain::TimelineDataset {
    moo_domain::TimelineDataset {
        key: crate::TimelineDatasetKey {
            symbol: crate::Security::new(crate::Market::Us, "AAPL"),
            requested_trading_date: date.into(),
            interval: crate::TimelineInterval::OneMinute,
            session_scope: crate::TimelineSessionScope::Regular,
        },
        represented_trading_date: Some(date.into()),
        session: None,
        generation: 7,
        revision,
        source: crate::TimelineDatasetSource::MemoryCache,
        acquisition_state: crate::TimelineAcquisitionState::Ready,
        points: vec![],
        first_timestamp: None,
        last_timestamp: None,
    }
}

fn legacy(dataset: &moo_domain::TimelineDataset) -> crate::TimelineSnapshot {
    crate::TimelineSnapshot {
        symbol: dataset.key.symbol.clone(),
        session: None,
        points: dataset.points.clone(),
        status: crate::TimelineStatus::Ready,
        generation: dataset.generation,
        revision: dataset.revision,
        requested_trading_date: Some(dataset.key.requested_trading_date.clone()),
        source: Some(dataset.source),
        acquisition_state: Some(dataset.acquisition_state),
    }
}

#[test]
fn pilot_selection_uses_exact_mirror_and_rejects_revision_or_date_mismatches() {
    let exact = dataset(4, "2026-08-03");
    let mut registry = moo_domain::CanonicalProductRegistry::default();
    let mut cache = moo_domain::CanonicalProductCache::new(4);
    let product = registry.adapt_timeline(&exact, 7).unwrap();
    assert_eq!(
        cache.mirror(
            moo_domain::ProductCacheScope::current("2026-08-03"),
            product
        ),
        moo_domain::ProductCacheWrite::Applied
    );
    assert!(matches!(
        read_owner_selection(&cache, &exact.key, Some(&legacy(&exact))),
        ReadOwnerSelection::Hit(_)
    ));
    assert_eq!(
        read_owner_selection(&cache, &exact.key, Some(&legacy(&dataset(5, "2026-08-03")))),
        ReadOwnerSelection::Mismatch
    );
    let wrong_date = dataset(4, "2026-08-02");
    assert_eq!(
        read_owner_selection(&cache, &wrong_date.key, Some(&legacy(&wrong_date))),
        ReadOwnerSelection::Miss
    );
}
