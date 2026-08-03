use std::time::Duration;

use tokio::time::Instant;

use super::{CachePolicy, CacheValue, ManualClock, TtlCache};

fn cache(clock: ManualClock, max_entries: usize) -> TtlCache<u32, String, ManualClock> {
    TtlCache::new(
        "metrics-test",
        CachePolicy {
            found_ttl: Duration::from_secs(10),
            not_found_ttl: Duration::from_secs(5),
            stale_if_error: Some(Duration::from_secs(20)),
            max_entries,
        },
        clock,
    )
}

#[tokio::test]
async fn exact_pre_expiry_expiry_and_post_expiry_boundaries() {
    let clock = ManualClock::new(Instant::now());
    let cache = cache(clock.clone(), 10);
    cache
        .insert_many([(1, CacheValue::Found("one".into()))])
        .await;

    clock.advance(Duration::from_secs(10) - Duration::from_nanos(1));
    assert!(cache.lookup_many(&[1]).await.fresh.contains_key(&1));
    clock.advance(Duration::from_nanos(1));
    assert_eq!(cache.lookup_many(&[1]).await.misses, vec![1]);
    clock.advance(Duration::from_nanos(1));
    assert_eq!(cache.lookup_many(&[1]).await.misses, vec![1]);
}

#[tokio::test]
async fn metrics_cover_hits_misses_loads_errors_suppression_insertions_and_stale() {
    let clock = ManualClock::new(Instant::now());
    let cache = cache(clock.clone(), 10);
    cache
        .insert_many([
            (1, CacheValue::Found("one".into())),
            (2, CacheValue::NotFound),
        ])
        .await;
    let _ = cache.lookup_many(&[1, 2, 3]).await;
    cache.record_load();
    cache.record_load_error();
    cache.record_suppressed_load();
    cache.record_stale_served(2);
    let metrics = cache.metrics().await;
    assert_eq!(metrics.hits, 1);
    assert_eq!(metrics.negative_hits, 1);
    assert_eq!(metrics.misses, 1);
    assert_eq!(metrics.loads, 1);
    assert_eq!(metrics.load_errors, 1);
    assert_eq!(metrics.suppressed_loads, 1);
    assert_eq!(metrics.insertions, 2);
    assert_eq!(metrics.stale_served, 2);
    assert_eq!(metrics.current_entries, 2);
}

#[tokio::test]
async fn reinsertion_replaces_value_without_increasing_entry_count() {
    let clock = ManualClock::new(Instant::now());
    let cache = cache(clock, 10);
    cache
        .insert_many([(1, CacheValue::Found("old".into()))])
        .await;
    cache
        .insert_many([(1, CacheValue::Found("new".into()))])
        .await;
    let lookup = cache.lookup_many(&[1]).await;
    assert_eq!(lookup.fresh.get(&1), Some(&CacheValue::Found("new".into())));
    assert_eq!(cache.metrics().await.current_entries, 1);
}

#[test]
fn source_contains_no_persistence_or_industry_knowledge() {
    let source = include_str!("store.rs");
    for forbidden in [
        "Industry",
        "Top30",
        "OwnerPlate",
        "OpenD",
        "serde",
        "std::fs",
        "tokio::fs",
        "File::",
        "Redis",
        "SQLite",
        "RocksDB",
        "sled",
    ] {
        assert!(
            !source.contains(forbidden),
            "generic cache contains {forbidden}"
        );
    }
}
