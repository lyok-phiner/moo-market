use std::{
    collections::{HashMap, VecDeque},
    hash::Hash,
    time::Duration,
};

use tokio::{
    sync::Mutex,
    time::{sleep, Instant},
};

use crate::MooError;

const DEFAULT_ENABLED: bool = true;
const DEFAULT_SAFETY_MARGIN_MS: u64 = 200;
const DEFAULT_3222_CAPACITY: usize = 10;
const DEFAULT_3213_CAPACITY: usize = 10;
const DEFAULT_3214_CAPACITY: usize = 10;
const DEFAULT_3203_CAPACITY: usize = 60;
const DEFAULT_WINDOW_MS: u64 = 30_000;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OpendRateLimitKey {
    InitConnect,
    QuoteGetMarketState,
    QuoteSub,
    QuoteGetBasicQot,
    QuoteGetCandles,
    QuoteGetTimeline,
    QuoteGetOrderBook,
    QuoteGetTicker,
    QuoteGetUserSecurityGroup,
    QuoteGetUserSecurity,
    QuoteModifyUserSecurity,
    QuoteGetSecuritySnapshot,
    RawUnknownProtocol(u32),
}

impl OpendRateLimitKey {
    pub fn proto_id(&self) -> Option<u32> {
        match self {
            Self::InitConnect => Some(1001),
            Self::QuoteGetMarketState => Some(3223),
            Self::QuoteSub => Some(3001),
            Self::QuoteGetBasicQot => Some(3004),
            Self::QuoteGetCandles => Some(3110),
            Self::QuoteGetTimeline => Some(3101),
            Self::QuoteGetOrderBook => Some(3012),
            Self::QuoteGetTicker => Some(3007),
            Self::QuoteGetUserSecurityGroup => Some(3222),
            Self::QuoteGetUserSecurity => Some(3213),
            Self::QuoteModifyUserSecurity => Some(3214),
            Self::QuoteGetSecuritySnapshot => Some(3203),
            Self::RawUnknownProtocol(proto_id) => Some(*proto_id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateLimitPolicy {
    FixedWindow {
        capacity: usize,
        window: Duration,
        burst_capacity: usize,
    },
    Unlimited,
    QuotaBased,
    Unknown {
        conservative: Option<(usize, Duration)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateLimitMode {
    Paced,
    Burst,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitPolicySnapshot {
    pub kind: &'static str,
    pub capacity: Option<usize>,
    pub window_ms: Option<u64>,
    pub burst_capacity: Option<usize>,
    pub conservative_capacity: Option<usize>,
    pub conservative_window_ms: Option<u64>,
}

impl RateLimitPolicySnapshot {
    fn from_policy(policy: &RateLimitPolicy) -> Self {
        match policy {
            RateLimitPolicy::FixedWindow {
                capacity,
                window,
                burst_capacity,
            } => Self {
                kind: "fixed_window",
                capacity: Some(*capacity),
                window_ms: Some(duration_to_ms(*window)),
                burst_capacity: Some(*burst_capacity),
                conservative_capacity: None,
                conservative_window_ms: None,
            },
            RateLimitPolicy::Unlimited => Self {
                kind: "unlimited",
                capacity: None,
                window_ms: None,
                burst_capacity: None,
                conservative_capacity: None,
                conservative_window_ms: None,
            },
            RateLimitPolicy::QuotaBased => Self {
                kind: "quota_based",
                capacity: None,
                window_ms: None,
                burst_capacity: None,
                conservative_capacity: None,
                conservative_window_ms: None,
            },
            RateLimitPolicy::Unknown { conservative } => Self {
                kind: "unknown",
                capacity: None,
                window_ms: None,
                burst_capacity: None,
                conservative_capacity: conservative.map(|(capacity, _)| capacity),
                conservative_window_ms: conservative.map(|(_, window)| duration_to_ms(window)),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitDecision {
    pub key: OpendRateLimitKey,
    pub waited: Duration,
    pub policy: RateLimitPolicySnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitBucketStats {
    pub key: OpendRateLimitKey,
    pub policy: RateLimitPolicySnapshot,
    pub total_requests: u64,
    pub total_waits: u64,
    pub total_wait_ms: u64,
    pub last_wait_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitManagerStats {
    pub enabled: bool,
    pub mode: RateLimitMode,
    pub buckets: Vec<RateLimitBucketStats>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedWindowOverride {
    pub capacity: usize,
    pub window: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpendRateLimitConfig {
    pub enabled: bool,
    pub mode: RateLimitMode,
    pub safety_margin: Duration,
    pub overrides: HashMap<u32, FixedWindowOverride>,
}

impl Default for OpendRateLimitConfig {
    fn default() -> Self {
        Self {
            enabled: DEFAULT_ENABLED,
            mode: RateLimitMode::Paced,
            safety_margin: Duration::from_millis(DEFAULT_SAFETY_MARGIN_MS),
            overrides: HashMap::new(),
        }
    }
}

impl OpendRateLimitConfig {
    pub fn from_env() -> Result<Self, MooError> {
        let mut config = Self::default();

        if let Ok(value) = std::env::var("MOO_OPEND_RATE_LIMIT_ENABLED") {
            config.enabled = parse_bool_env("MOO_OPEND_RATE_LIMIT_ENABLED", &value)?;
        }
        if let Ok(value) = std::env::var("MOO_OPEND_RATE_LIMIT_MODE") {
            config.mode = parse_mode_env(&value)?;
        }
        if let Ok(value) = std::env::var("MOO_OPEND_RATE_LIMIT_SAFETY_MARGIN_MS") {
            config.safety_margin = Duration::from_millis(parse_non_negative_u64(
                "MOO_OPEND_RATE_LIMIT_SAFETY_MARGIN_MS",
                &value,
            )?);
        }

        for proto_id in [3222_u32, 3213_u32, 3214_u32, 3203_u32] {
            let capacity_name = format!("MOO_RATE_LIMIT_{proto_id}_CAPACITY");
            let window_name = format!("MOO_RATE_LIMIT_{proto_id}_WINDOW_MS");
            let capacity = std::env::var(&capacity_name).ok();
            let window = std::env::var(&window_name).ok();
            if capacity.is_none() && window.is_none() {
                continue;
            }

            let default = default_fixed_window_override(proto_id)?;
            let parsed_capacity = match capacity {
                Some(value) => parse_non_zero_usize(&capacity_name, &value)?,
                None => default.capacity,
            };
            let parsed_window = match window {
                Some(value) => Duration::from_millis(parse_non_zero_u64(&window_name, &value)?),
                None => default.window,
            };
            config.overrides.insert(
                proto_id,
                FixedWindowOverride {
                    capacity: parsed_capacity,
                    window: parsed_window,
                },
            );
        }

        Ok(config)
    }
}

#[derive(Debug)]
struct RateLimitBucket {
    policy: RateLimitPolicy,
    next_available_at: Option<Instant>,
    burst_reservations: VecDeque<Instant>,
    total_requests: u64,
    total_waits: u64,
    total_wait_ms: u64,
    last_wait_ms: u64,
}

impl RateLimitBucket {
    fn new(policy: RateLimitPolicy) -> Self {
        Self {
            policy,
            next_available_at: None,
            burst_reservations: VecDeque::new(),
            total_requests: 0,
            total_waits: 0,
            total_wait_ms: 0,
            last_wait_ms: 0,
        }
    }

    fn record_wait(&mut self, waited: Duration) {
        self.total_requests += 1;
        let waited_ms = duration_to_ms(waited);
        self.last_wait_ms = waited_ms;
        if waited_ms > 0 {
            self.total_waits += 1;
            self.total_wait_ms = self.total_wait_ms.saturating_add(waited_ms);
        }
    }

    fn stats(&self, key: OpendRateLimitKey) -> RateLimitBucketStats {
        RateLimitBucketStats {
            key,
            policy: RateLimitPolicySnapshot::from_policy(&self.policy),
            total_requests: self.total_requests,
            total_waits: self.total_waits,
            total_wait_ms: self.total_wait_ms,
            last_wait_ms: self.last_wait_ms,
        }
    }
}

#[derive(Debug)]
pub struct OpendRateLimitManager {
    config: OpendRateLimitConfig,
    registry: HashMap<OpendRateLimitKey, RateLimitPolicy>,
    buckets: Mutex<HashMap<OpendRateLimitKey, std::sync::Arc<Mutex<RateLimitBucket>>>>,
}

impl OpendRateLimitManager {
    pub fn new(config: OpendRateLimitConfig) -> Result<Self, MooError> {
        let registry = build_policy_registry(&config)?;
        Ok(Self {
            config,
            registry,
            buckets: Mutex::new(HashMap::new()),
        })
    }

    pub fn config(&self) -> &OpendRateLimitConfig {
        &self.config
    }

    pub fn policy_for(&self, key: &OpendRateLimitKey) -> RateLimitPolicy {
        self.registry.get(key).cloned().unwrap_or(match key {
            OpendRateLimitKey::RawUnknownProtocol(_) => {
                RateLimitPolicy::Unknown { conservative: None }
            }
            _ => RateLimitPolicy::Unknown { conservative: None },
        })
    }

    pub async fn wait_for(&self, key: OpendRateLimitKey) -> Result<RateLimitDecision, MooError> {
        let policy = self.policy_for(&key);
        let bucket = self.bucket_for(key.clone(), policy.clone()).await;
        let waited = {
            let mut bucket = bucket.lock().await;
            let fixed_window = match bucket.policy.clone() {
                RateLimitPolicy::FixedWindow {
                    capacity,
                    window,
                    burst_capacity: _,
                } => Some((capacity, window)),
                RateLimitPolicy::Unlimited
                | RateLimitPolicy::QuotaBased
                | RateLimitPolicy::Unknown { .. } => None,
            };
            let waited = if !self.config.enabled {
                Duration::ZERO
            } else {
                match (&self.config.mode, fixed_window) {
                    (RateLimitMode::Paced, Some((capacity, window))) => reserve_paced_slot(
                        &mut bucket.next_available_at,
                        capacity,
                        window,
                        self.config.safety_margin,
                    ),
                    (RateLimitMode::Burst, Some((capacity, window))) => reserve_burst_slot(
                        &mut bucket.burst_reservations,
                        capacity,
                        window,
                        self.config.safety_margin,
                    ),
                    (_, None) => Duration::ZERO,
                }
            };
            bucket.record_wait(waited);
            waited
        };

        if waited > Duration::ZERO {
            sleep(waited).await;
        }

        Ok(RateLimitDecision {
            key,
            waited,
            policy: RateLimitPolicySnapshot::from_policy(&policy),
        })
    }

    pub async fn stats(&self) -> RateLimitManagerStats {
        let bucket_entries = {
            let buckets = self.buckets.lock().await;
            buckets
                .iter()
                .map(|(key, bucket)| (key.clone(), std::sync::Arc::clone(bucket)))
                .collect::<Vec<_>>()
        };

        let mut stats = Vec::with_capacity(bucket_entries.len());
        for (key, bucket) in bucket_entries {
            stats.push(bucket.lock().await.stats(key));
        }
        stats.sort_by_key(|entry| entry.key.proto_id().unwrap_or(u32::MAX));

        RateLimitManagerStats {
            enabled: self.config.enabled,
            mode: self.config.mode.clone(),
            buckets: stats,
        }
    }

    async fn bucket_for(
        &self,
        key: OpendRateLimitKey,
        policy: RateLimitPolicy,
    ) -> std::sync::Arc<Mutex<RateLimitBucket>> {
        let mut buckets = self.buckets.lock().await;
        buckets
            .entry(key)
            .or_insert_with(|| std::sync::Arc::new(Mutex::new(RateLimitBucket::new(policy))))
            .clone()
    }
}

fn build_policy_registry(
    config: &OpendRateLimitConfig,
) -> Result<HashMap<OpendRateLimitKey, RateLimitPolicy>, MooError> {
    let mut registry = HashMap::new();
    registry.insert(OpendRateLimitKey::InitConnect, RateLimitPolicy::Unlimited);
    registry.insert(
        OpendRateLimitKey::QuoteGetMarketState,
        RateLimitPolicy::Unknown { conservative: None },
    );
    registry.insert(OpendRateLimitKey::QuoteSub, RateLimitPolicy::QuotaBased);
    registry.insert(
        OpendRateLimitKey::QuoteGetBasicQot,
        RateLimitPolicy::Unlimited,
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetOrderBook,
        RateLimitPolicy::Unlimited,
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetCandles,
        RateLimitPolicy::Unlimited,
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetTimeline,
        RateLimitPolicy::Unlimited,
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetTicker,
        RateLimitPolicy::Unlimited,
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetUserSecurityGroup,
        fixed_window_policy(3222, config)?,
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetUserSecurity,
        fixed_window_policy(3213, config)?,
    );
    registry.insert(
        OpendRateLimitKey::QuoteModifyUserSecurity,
        fixed_window_policy(3214, config)?,
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetSecuritySnapshot,
        fixed_window_policy(3203, config)?,
    );
    Ok(registry)
}

fn fixed_window_policy(
    proto_id: u32,
    config: &OpendRateLimitConfig,
) -> Result<RateLimitPolicy, MooError> {
    let default = default_fixed_window_override(proto_id)?;
    let resolved = config.overrides.get(&proto_id).cloned().unwrap_or(default);
    if resolved.capacity == 0 {
        return Err(MooError::InvalidConfig(format!(
            "MOO_RATE_LIMIT_{proto_id}_CAPACITY must be non-zero"
        )));
    }
    if resolved.window.is_zero() {
        return Err(MooError::InvalidConfig(format!(
            "MOO_RATE_LIMIT_{proto_id}_WINDOW_MS must be non-zero"
        )));
    }
    Ok(RateLimitPolicy::FixedWindow {
        capacity: resolved.capacity,
        window: resolved.window,
        burst_capacity: 1,
    })
}

fn default_fixed_window_override(proto_id: u32) -> Result<FixedWindowOverride, MooError> {
    let capacity = match proto_id {
        3222 => DEFAULT_3222_CAPACITY,
        3213 => DEFAULT_3213_CAPACITY,
        3214 => DEFAULT_3214_CAPACITY,
        3203 => DEFAULT_3203_CAPACITY,
        other => {
            return Err(MooError::InvalidConfig(format!(
                "no default fixed window override for proto_id={other}"
            )))
        }
    };
    Ok(FixedWindowOverride {
        capacity,
        window: Duration::from_millis(DEFAULT_WINDOW_MS),
    })
}

fn reserve_paced_slot(
    next_available_at: &mut Option<Instant>,
    capacity: usize,
    window: Duration,
    safety_margin: Duration,
) -> Duration {
    let spacing = paced_spacing(window, capacity, safety_margin);
    let now = Instant::now();
    let slot = next_available_at.unwrap_or(now).max(now);
    let waited = slot.saturating_duration_since(now);
    *next_available_at = Some(slot + spacing);
    waited
}

fn reserve_burst_slot(
    reservations: &mut VecDeque<Instant>,
    capacity: usize,
    window: Duration,
    safety_margin: Duration,
) -> Duration {
    let now = Instant::now();
    while let Some(front) = reservations.front().copied() {
        if front + window <= now {
            reservations.pop_front();
        } else {
            break;
        }
    }

    let wait_until = if reservations.len() < capacity {
        now
    } else {
        reservations
            .front()
            .copied()
            .unwrap_or(now)
            .checked_add(window + safety_margin)
            .unwrap_or(now)
    };

    let waited = wait_until.saturating_duration_since(now);
    reservations.push_back(wait_until);
    waited
}

fn paced_spacing(window: Duration, capacity: usize, safety_margin: Duration) -> Duration {
    let base_ms = (duration_to_ms(window) / capacity as u64).max(1);
    Duration::from_millis(base_ms).saturating_add(safety_margin)
}

fn duration_to_ms(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

fn parse_bool_env(name: &str, value: &str) -> Result<bool, MooError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        other => Err(MooError::InvalidConfig(format!(
            "{name} must be true, false, 1, or 0; got {other}"
        ))),
    }
}

fn parse_mode_env(value: &str) -> Result<RateLimitMode, MooError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "paced" => Ok(RateLimitMode::Paced),
        "burst" => Ok(RateLimitMode::Burst),
        other => Err(MooError::InvalidConfig(format!(
            "MOO_OPEND_RATE_LIMIT_MODE must be paced or burst; got {other}"
        ))),
    }
}

fn parse_non_negative_u64(name: &str, value: &str) -> Result<u64, MooError> {
    value.parse::<u64>().map_err(|err| {
        MooError::InvalidConfig(format!("{name} must be a non-negative integer: {err}"))
    })
}

fn parse_non_zero_u64(name: &str, value: &str) -> Result<u64, MooError> {
    let parsed = parse_non_negative_u64(name, value)?;
    if parsed == 0 {
        return Err(MooError::InvalidConfig(format!("{name} must be non-zero")));
    }
    Ok(parsed)
}

fn parse_non_zero_usize(name: &str, value: &str) -> Result<usize, MooError> {
    let parsed = value.parse::<usize>().map_err(|err| {
        MooError::InvalidConfig(format!("{name} must be a non-negative integer: {err}"))
    })?;
    if parsed == 0 {
        return Err(MooError::InvalidConfig(format!("{name} must be non-zero")));
    }
    Ok(parsed)
}

pub fn is_opend_rate_limit_error(err: &MooError) -> bool {
    let msg = err.to_string().to_ascii_lowercase();
    msg.contains("high frequency")
        || msg.contains("too frequent")
        || msg.contains("frequency")
        || msg.contains("rate limit")
        || msg.contains("too many requests")
}

#[cfg(test)]
mod tests {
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
        let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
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
        let manager = std::sync::Arc::new(
            OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap(),
        );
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
        assert!(
            (first.waited == Duration::ZERO && second.waited >= Duration::from_millis(3_200))
                || (second.waited == Duration::ZERO
                    && first.waited >= Duration::from_millis(3_200))
        );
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
}
