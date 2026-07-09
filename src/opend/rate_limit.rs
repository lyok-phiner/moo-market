use std::{collections::HashMap, collections::VecDeque, time::Duration};

use tokio::{
    sync::Mutex,
    time::{sleep, Instant},
};

use crate::MooError;

use super::rate_limit_policy::{build_policy_registry, duration_to_ms};
pub use super::rate_limit_policy::{
    is_opend_rate_limit_error, FixedWindowOverride, OpendRateLimitConfig, OpendRateLimitKey,
    RateLimitMode, RateLimitPolicy, RateLimitPolicySnapshot,
};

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

#[cfg(test)]
#[path = "rate_limit_tests.rs"]
mod rate_limit_tests;
