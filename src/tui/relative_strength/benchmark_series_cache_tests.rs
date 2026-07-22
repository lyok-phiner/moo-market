use super::benchmark::*;
use crate::{Market, Security};

fn qqq() -> Security {
    Security::new(Market::Us, "QQQ")
}
fn cibr() -> Security {
    Security::new(Market::Us, "CIBR")
}
fn soxx() -> Security {
    Security::new(Market::Us, "SOXX")
}

#[test]
fn default_config_only_requires_qqq() {
    let mut required = std::collections::BTreeSet::new();
    required.insert(qqq());
    let mut cache = BenchmarkSeriesCache::default();
    let diff = cache.compute_request_diff(&required);
    assert!(diff.to_request.contains(&qqq()));
    assert!(diff.already_ready.is_empty());
    assert!(diff.no_longer_required.is_empty());
}

#[test]
fn loading_cached_benchmark_not_in_to_request() {
    let mut cache = BenchmarkSeriesCache::default();
    cache.mark_loading(&qqq());
    let mut required = std::collections::BTreeSet::new();
    required.insert(qqq());
    let diff = cache.compute_request_diff(&required);
    assert!(
        diff.already_loading.contains(&qqq()),
        "Loading entry must be in already_loading, not to_request"
    );
    assert!(!diff.to_request.contains(&qqq()));
}

#[test]
fn loading_cibr_cached_not_in_to_request() {
    let mut cache = BenchmarkSeriesCache::default();
    let cibr = Security::new(Market::Us, "CIBR");
    cache.mark_loading(&cibr);
    let mut required = std::collections::BTreeSet::new();
    required.insert(cibr.clone());
    let diff = cache.compute_request_diff(&required);
    assert!(diff.already_loading.contains(&cibr));
    assert!(!diff.to_request.contains(&cibr));
}

#[test]
fn ready_cached_benchmark_not_in_to_request() {
    let mut cache = BenchmarkSeriesCache::default();
    cache.entries.insert(
        qqq(),
        BenchmarkSeriesEntry {
            security: qqq(),
            status: BenchmarkSeriesStatus::Ready,
            request_generation: 1,
            params: BenchmarkHistoryParams::default(),
            updated_at: std::time::Instant::now(),
            ready_series: None,
            retry: BenchmarkRetryState::default(),
        },
    );
    let mut required = std::collections::BTreeSet::new();
    required.insert(qqq());
    let diff = cache.compute_request_diff(&required);
    assert!(diff.already_ready.contains(&qqq()));
    assert!(!diff.to_request.contains(&qqq()));
}

#[test]
fn ready_history_can_be_replayed_into_a_new_engine_binding() {
    let mut cache = BenchmarkSeriesCache::default();
    let security = qqq();
    let candle = crate::ipc::KlineCandleView {
        security: security.clone(),
        period: crate::KlinePeriod::Min1,
        time_key: "2026-07-10 09:30:00".into(),
        open: 100.0,
        high: 100.0,
        low: 100.0,
        close: 100.0,
        volume: None,
        turnover: None,
        is_blank: false,
        update_time: None,
    };
    cache.entries.insert(
        security.clone(),
        BenchmarkSeriesEntry {
            security,
            status: BenchmarkSeriesStatus::Ready,
            request_generation: 1,
            params: BenchmarkHistoryParams::default(),
            updated_at: std::time::Instant::now(),
            ready_series: Some(BenchmarkReadySeries {
                bar_count: 1,
                first_timestamp: candle.time_key.clone(),
                last_timestamp: candle.time_key.clone(),
                received_at: std::time::Instant::now(),
                candles: vec![candle],
            }),
            retry: BenchmarkRetryState::default(),
        },
    );
    let results = cache.ready_history_results();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].security, qqq());
    assert_eq!(results[0].candles[0].close, 100.0);
}

#[test]
fn invalidated_benchmark_requires_new_request_but_unrelated_input_stays_ready() {
    let mut cache = BenchmarkSeriesCache::default();
    cache.entries.insert(
        qqq(),
        BenchmarkSeriesEntry {
            security: qqq(),
            status: BenchmarkSeriesStatus::Ready,
            request_generation: 1,
            params: BenchmarkHistoryParams::default(),
            updated_at: std::time::Instant::now(),
            ready_series: None,
            retry: BenchmarkRetryState::default(),
        },
    );
    cache.entries.insert(
        cibr(),
        BenchmarkSeriesEntry {
            security: cibr(),
            status: BenchmarkSeriesStatus::Ready,
            request_generation: 1,
            params: BenchmarkHistoryParams::default(),
            updated_at: std::time::Instant::now(),
            ready_series: None,
            retry: BenchmarkRetryState::default(),
        },
    );
    cache.invalidate_benchmarks([cibr()]);
    let required = std::collections::BTreeSet::from([qqq(), cibr()]);
    let diff = cache.compute_request_diff(&required);
    assert!(diff.to_request.contains(&cibr()));
    assert!(diff.already_ready.contains(&qqq()));
}

#[test]
fn new_benchmark_added_to_request() {
    let mut cache = BenchmarkSeriesCache::default();
    let mut required = std::collections::BTreeSet::new();
    required.insert(qqq());
    required.insert(cibr());
    let diff = cache.compute_request_diff(&required);
    assert!(diff.to_request.contains(&cibr()));
    assert!(diff.to_request.contains(&qqq()));
}

#[test]
fn removed_benchmark_in_no_longer_required() {
    let mut cache = BenchmarkSeriesCache::default();
    cache.entries.insert(
        cibr(),
        BenchmarkSeriesEntry::new(cibr(), BenchmarkHistoryParams::default()),
    );
    let mut required = std::collections::BTreeSet::new();
    required.insert(qqq());
    let diff = cache.compute_request_diff(&required);
    assert!(diff.no_longer_required.contains(&cibr()));
}

#[test]
fn duplicate_benchmark_deduplicated() {
    let mut required = std::collections::BTreeSet::new();
    required.insert(qqq());
    required.insert(qqq()); // duplicate via BTreeSet is deduplicated, so only one
    assert_eq!(required.len(), 1);
}

#[test]
fn mark_loading_changes_status() {
    let mut cache = BenchmarkSeriesCache::default();
    cache.mark_loading(&cibr());
    let entry = cache.entries.get(&cibr()).unwrap();
    assert_eq!(entry.status, BenchmarkSeriesStatus::Loading);
    assert_eq!(entry.request_generation, 1);
}

#[test]
fn error_benchmark_retries() {
    let mut cache = BenchmarkSeriesCache::default();
    cache.entries.insert(
        soxx(),
        BenchmarkSeriesEntry {
            security: soxx(),
            status: BenchmarkSeriesStatus::Error(BenchmarkSeriesError::TemporaryUnavailable),
            request_generation: 0,
            params: BenchmarkHistoryParams::default(),
            updated_at: std::time::Instant::now(),
            ready_series: None,
            retry: BenchmarkRetryState::default(),
        },
    );
    let mut required = std::collections::BTreeSet::new();
    required.insert(soxx());
    let diff = cache.compute_request_diff(&required);
    assert!(
        diff.to_request.contains(&soxx()),
        "error benchmark must be retried"
    );
}
