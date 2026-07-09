use super::*;
use crate::opend::is_opend_rate_limit_error;
use std::time::Duration;

#[test]
fn test_custom_group_cache_is_fresh() {
    let cache = CustomGroupCache::new(vec![]);
    assert!(cache.is_fresh(Duration::from_secs(3600)));
}

#[test]
fn test_custom_group_cache_is_not_fresh() {
    let cache = CustomGroupCache::new(vec![]);
    assert!(!cache.is_fresh(Duration::from_nanos(1)));
}

#[test]
fn test_custom_group_cache_groups() {
    let groups = vec![WatchlistGroup {
        name: "test".to_string(),
        group_type: WatchlistGroupType::Custom,
        raw_name_hex: None,
    }];
    let cache = CustomGroupCache::new(groups.clone());
    assert_eq!(cache.groups(), &groups);
}

#[test]
fn test_custom_group_cache_is_empty() {
    let cache = CustomGroupCache::new(vec![]);
    assert!(cache.is_empty());
}

#[test]
fn test_custom_group_cache_not_empty() {
    let cache = CustomGroupCache::new(vec![WatchlistGroup {
        name: "test".to_string(),
        group_type: WatchlistGroupType::Custom,
        raw_name_hex: None,
    }]);
    assert!(!cache.is_empty());
}

#[test]
fn test_is_opend_rate_limit_error_high_frequency() {
    let err =
        MooError::Internal("Get Watchlist Groups request failed due to high frequency".to_string());
    assert!(is_opend_rate_limit_error(&err));
}

#[test]
fn test_is_opend_rate_limit_error_too_frequent() {
    let err = MooError::Internal("request too frequent, try again later".to_string());
    assert!(is_opend_rate_limit_error(&err));
}

#[test]
fn test_is_opend_rate_limit_error_case_insensitive() {
    let err = MooError::Internal("High Frequency request".to_string());
    assert!(is_opend_rate_limit_error(&err));
}

#[test]
fn test_is_opend_rate_limit_error_other_error() {
    let err = MooError::Internal("some other error".to_string());
    assert!(!is_opend_rate_limit_error(&err));
}

#[test]
fn test_is_opend_rate_limit_error_timeout() {
    let err = MooError::Timeout;
    assert!(!is_opend_rate_limit_error(&err));
}

#[test]
fn test_is_opend_rate_limit_error_too_many_requests() {
    let err = MooError::Internal("too many requests from opend".to_string());
    assert!(is_opend_rate_limit_error(&err));
}
