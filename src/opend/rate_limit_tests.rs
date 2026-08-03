use super::*;
use std::sync::{Mutex as StdMutex, OnceLock};

fn env_lock() -> &'static StdMutex<()> {
    static LOCK: OnceLock<StdMutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| StdMutex::new(()))
}

#[test]
fn default_registry_includes_all_known_keys() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
    for key in [
        OpendRateLimitKey::InitConnect,
        OpendRateLimitKey::QuoteGetMarketState,
        OpendRateLimitKey::QuoteSub,
        OpendRateLimitKey::QuoteGetBasicQot,
        OpendRateLimitKey::QuoteGetCandles,
        OpendRateLimitKey::QuoteGetTimeline,
        OpendRateLimitKey::QuoteGetOrderBook,
        OpendRateLimitKey::QuoteGetTicker,
        OpendRateLimitKey::QuoteGetUserSecurityGroup,
        OpendRateLimitKey::QuoteGetUserSecurity,
        OpendRateLimitKey::QuoteModifyUserSecurity,
        OpendRateLimitKey::QuoteGetSecuritySnapshot,
    ] {
        assert!(manager.registry.contains_key(&key), "missing key: {key:?}");
    }
}

#[test]
fn policy_registry_uses_expected_defaults() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetUserSecurityGroup),
        RateLimitPolicy::FixedWindow {
            capacity: 10,
            window: Duration::from_secs(30),
            burst_capacity: 1,
        }
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetUserSecurity),
        RateLimitPolicy::FixedWindow {
            capacity: 10,
            window: Duration::from_secs(30),
            burst_capacity: 1,
        }
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteModifyUserSecurity),
        RateLimitPolicy::FixedWindow {
            capacity: 10,
            window: Duration::from_secs(30),
            burst_capacity: 1,
        }
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetSecuritySnapshot),
        RateLimitPolicy::FixedWindow {
            capacity: 60,
            window: Duration::from_secs(30),
            burst_capacity: 1,
        }
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetBasicQot),
        RateLimitPolicy::Unlimited
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetOrderBook),
        RateLimitPolicy::Unlimited
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetTimeline),
        RateLimitPolicy::Unlimited
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetTicker),
        RateLimitPolicy::Unlimited
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteSub),
        RateLimitPolicy::QuotaBased
    );
    assert_eq!(
        manager.policy_for(&OpendRateLimitKey::QuoteGetMarketState),
        RateLimitPolicy::Unknown { conservative: None }
    );
}

#[tokio::test(start_paused = true)]
async fn paced_limiter_first_call_has_no_wait() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
    let decision = manager
        .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
        .await
        .unwrap();
    assert_eq!(decision.waited, Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn paced_limiter_second_call_waits_expected_spacing() {
    let config = OpendRateLimitConfig {
        mode: RateLimitMode::Paced, // paced-mode semantics are preserved
        ..Default::default()
    };
    let manager = OpendRateLimitManager::new(config).unwrap();
    manager
        .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
        .await
        .unwrap();
    let decision = manager
        .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
        .await
        .unwrap();
    assert!(decision.waited >= Duration::from_millis(3_200));
    assert!(decision.waited < Duration::from_millis(3_300));
}

#[tokio::test(start_paused = true)]
async fn different_buckets_do_not_block_each_other() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
    manager
        .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
        .await
        .unwrap();
    let decision = manager
        .wait_for(OpendRateLimitKey::QuoteGetUserSecurity)
        .await
        .unwrap();
    assert_eq!(decision.waited, Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn disabled_manager_never_waits() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig {
        enabled: false,
        ..OpendRateLimitConfig::default()
    })
    .unwrap();
    manager
        .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
        .await
        .unwrap();
    let decision = manager
        .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
        .await
        .unwrap();
    assert_eq!(decision.waited, Duration::ZERO);
}

#[test]
fn invalid_config_capacity_zero_fails() {
    let mut config = OpendRateLimitConfig::default();
    config.overrides.insert(
        3222,
        FixedWindowOverride {
            capacity: 0,
            window: Duration::from_secs(30),
        },
    );
    let err = OpendRateLimitManager::new(config).unwrap_err();
    assert!(err.to_string().contains("3222"));
}

#[test]
fn env_override_parses_correctly() {
    let _guard = env_lock().lock().unwrap();
    std::env::set_var("MOO_OPEND_RATE_LIMIT_ENABLED", "false");
    std::env::set_var("MOO_OPEND_RATE_LIMIT_MODE", "burst");
    std::env::set_var("MOO_OPEND_RATE_LIMIT_SAFETY_MARGIN_MS", "250");
    std::env::set_var("MOO_RATE_LIMIT_3222_CAPACITY", "7");
    std::env::set_var("MOO_RATE_LIMIT_3222_WINDOW_MS", "21000");

    let config = OpendRateLimitConfig::from_env().unwrap();
    assert!(!config.enabled);
    assert_eq!(config.mode, RateLimitMode::Burst);
    assert_eq!(config.safety_margin, Duration::from_millis(250));
    assert_eq!(config.overrides.get(&3222).unwrap().capacity, 7);
    assert_eq!(
        config.overrides.get(&3222).unwrap().window,
        Duration::from_millis(21_000)
    );

    std::env::remove_var("MOO_OPEND_RATE_LIMIT_ENABLED");
    std::env::remove_var("MOO_OPEND_RATE_LIMIT_MODE");
    std::env::remove_var("MOO_OPEND_RATE_LIMIT_SAFETY_MARGIN_MS");
    std::env::remove_var("MOO_RATE_LIMIT_3222_CAPACITY");
    std::env::remove_var("MOO_RATE_LIMIT_3222_WINDOW_MS");
}

#[tokio::test(start_paused = true)]
async fn slot_reservation_avoids_concurrent_double_release() {
    let manager =
        std::sync::Arc::new(OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap());
    let first = tokio::spawn({
        let manager = manager.clone();
        async move {
            manager
                .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
                .await
                .unwrap()
        }
    });
    let second = tokio::spawn({
        let manager = manager.clone();
        async move {
            manager
                .wait_for(OpendRateLimitKey::QuoteGetUserSecurityGroup)
                .await
                .unwrap()
        }
    });
    let first = first.await.unwrap();
    let second = second.await.unwrap();
    // Burst semantics (default since 000P.5): the 3222 policy has capacity 10,
    // so two concurrent reservations both fit the window without double-release.
    assert_eq!(first.waited, Duration::ZERO);
    assert_eq!(second.waited, Duration::ZERO);
}

#[test]
fn high_frequency_classifier_detects_all_keywords() {
    for message in [
        "high frequency",
        "too frequent",
        "frequency limit hit",
        "rate limit exceeded",
        "too many requests",
    ] {
        assert!(is_opend_rate_limit_error(&MooError::Internal(
            message.to_string()
        )));
    }
}

#[tokio::test(start_paused = true)]
async fn unlimited_policy_does_not_sleep() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
    let decision = manager
        .wait_for(OpendRateLimitKey::QuoteGetBasicQot)
        .await
        .unwrap();
    assert_eq!(decision.policy.kind, "unlimited");
    assert_eq!(decision.waited, Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn unknown_protocol_uses_unknown_policy() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
    let decision = manager
        .wait_for(OpendRateLimitKey::RawUnknownProtocol(9999))
        .await
        .unwrap();
    assert_eq!(decision.policy.kind, "unknown");
    assert_eq!(decision.waited, Duration::ZERO);
}
