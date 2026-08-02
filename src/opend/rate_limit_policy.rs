use std::{collections::HashMap, time::Duration};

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
    QuoteGetPlateSet,
    QuoteGetRiseFallDistribution,
    RawUnknownProtocol(u32),
}

impl OpendRateLimitKey {
    pub fn proto_id(&self) -> Option<u32> {
        match self {
            Self::InitConnect => Some(1001),
            Self::QuoteGetMarketState => Some(3223),
            Self::QuoteSub => Some(3001),
            Self::QuoteGetBasicQot => Some(3004),
            Self::QuoteGetCandles => Some(3006),
            Self::QuoteGetTimeline => Some(3008),
            Self::QuoteGetOrderBook => Some(3012),
            Self::QuoteGetTicker => Some(3010),
            Self::QuoteGetUserSecurityGroup => Some(3222),
            Self::QuoteGetUserSecurity => Some(3213),
            Self::QuoteModifyUserSecurity => Some(3214),
            Self::QuoteGetSecuritySnapshot => Some(3203),
            Self::QuoteGetPlateSet => Some(3204),
            Self::QuoteGetRiseFallDistribution => Some(3433),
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
    pub(super) fn from_policy(policy: &RateLimitPolicy) -> Self {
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
            // 000P.5: OpenD enforces per-window burst limits ("Maximum N times
            // per 30 seconds"), not rate pacing. Burst semantics let legitimate
            // startup bursts (price timeline baselines + RS hydration) go
            // through up to the documented window, then wait — instead of
            // pacing every request (700ms+) and stalling startup.
            mode: RateLimitMode::Burst,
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

pub(super) fn build_policy_registry(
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
        // 000P.5: Qot_RequestHistoryKL/GetKL share this key. OpenD rejects
        // bursts beyond 60 per 30 seconds (live: "Maximum 60 times per 30
        // seconds"). Without a local window the RS hydration + price timeline
        // baselines burst straight past it and fail. Model the documented
        // server limit as a fixed window.
        OpendRateLimitKey::QuoteGetCandles,
        RateLimitPolicy::FixedWindow {
            capacity: 60,
            window: Duration::from_millis(DEFAULT_WINDOW_MS),
            burst_capacity: 60,
        },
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
    registry.insert(
        OpendRateLimitKey::QuoteGetPlateSet,
        RateLimitPolicy::FixedWindow {
            capacity: 10,
            window: Duration::from_millis(DEFAULT_WINDOW_MS),
            burst_capacity: 10,
        },
    );
    registry.insert(
        OpendRateLimitKey::QuoteGetRiseFallDistribution,
        RateLimitPolicy::FixedWindow {
            capacity: 60,
            window: Duration::from_millis(DEFAULT_WINDOW_MS),
            burst_capacity: 60,
        },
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

pub(super) fn duration_to_ms(duration: Duration) -> u64 {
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
