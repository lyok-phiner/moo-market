use super::*;
use std::sync::atomic::AtomicUsize;

fn result(code: &str) -> IndustryDetailResult {
    IndustryDetailResult {
        industry_code: code.into(),
        industry_name: code.into(),
        change_pct: Some(1.0),
        up_count: 0,
        down_count: 0,
        flat_count: 0,
        valid_count: 0,
        constituent_count: 0,
        top_gainers: Vec::new(),
        top_losers: Vec::new(),
        constituents: Vec::new(),
        fetched_at: std::time::SystemTime::now(),
        stale: false,
        refresh_error: None,
        cache_hit: false,
        connection_generation: 0,
    }
}

#[tokio::test]
async fn fresh_hit_avoids_loader() {
    let cache = IndustryDetailCache::new(Duration::from_secs(10), Duration::from_secs(10), 4);
    let calls = AtomicUsize::new(0);
    cache
        .get_or_load("A", false, 1, || async { Ok(result("A")) })
        .await
        .unwrap();
    let (cached, outcome) = cache
        .get_or_load("A", false, 1, || async {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(result("A"))
        })
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert!(cached.cache_hit);
    assert_eq!(outcome.state, IndustryDetailCacheState::Fresh);
}

#[tokio::test]
async fn expired_refresh_success_replaces_and_failure_returns_stale() {
    let cache = IndustryDetailCache::new(Duration::from_millis(1), Duration::from_secs(10), 4);
    cache
        .get_or_load("A", false, 1, || async { Ok(result("A")) })
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(3)).await;
    let mut newer = result("A");
    newer.industry_name = "newer".into();
    let (fresh, _) = cache
        .get_or_load("A", false, 1, || async { Ok(newer) })
        .await
        .unwrap();
    assert_eq!(fresh.industry_name, "newer");
    tokio::time::sleep(Duration::from_millis(3)).await;
    let (stale, _) = cache
        .get_or_load("A", false, 1, || async {
            Err(MooError::Internal("temporary failure".into()))
        })
        .await
        .unwrap();
    assert!(stale.stale);
    assert!(stale.cache_hit);
    assert_eq!(
        stale.refresh_error.as_deref(),
        Some("internal error: temporary failure")
    );
}

#[tokio::test]
async fn missing_failure_is_typed_error() {
    let cache = IndustryDetailCache::new(Duration::from_secs(1), Duration::from_secs(1), 4);
    assert!(cache
        .get_or_load("A", false, 1, || async {
            Err(MooError::Internal("missing".into()))
        })
        .await
        .is_err());
}

#[tokio::test]
async fn max_entries_evicts_least_recently_used_deterministically() {
    let cache = IndustryDetailCache::new(Duration::from_secs(10), Duration::from_secs(10), 2);
    for code in ["A", "B"] {
        cache
            .get_or_load(code, false, 1, || async { Ok(result(code)) })
            .await
            .unwrap();
    }
    cache
        .get_or_load("A", false, 1, || async { Ok(result("A")) })
        .await
        .unwrap();
    cache
        .get_or_load("C", false, 1, || async { Ok(result("C")) })
        .await
        .unwrap();
    assert_eq!(cache.len().await, 2);
    assert!(cache.contains("A").await);
    assert!(cache.contains("C").await);
    assert!(!cache.contains("B").await);
}

#[tokio::test]
async fn same_key_concurrency_coalesces_and_different_keys_are_independent() {
    let cache = Arc::new(IndustryDetailCache::new(
        Duration::from_secs(10),
        Duration::from_secs(10),
        4,
    ));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut joins = Vec::new();
    for _ in 0..2 {
        let cache = cache.clone();
        let calls = calls.clone();
        joins.push(tokio::spawn(async move {
            cache
                .get_or_load("A", false, 1, || async move {
                    calls.fetch_add(1, Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    Ok(result("A"))
                })
                .await
                .unwrap()
        }));
    }
    for join in joins {
        join.await.unwrap();
    }
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    let started = Instant::now();
    let a = cache.get_or_load("B", true, 1, || async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        Ok(result("B"))
    });
    let b = cache.get_or_load("C", true, 1, || async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        Ok(result("C"))
    });
    let (a, b) = tokio::join!(a, b);
    a.unwrap();
    b.unwrap();
    assert!(started.elapsed() < Duration::from_millis(55));
}
