use std::fmt;

/// Classification of subscription errors for retry decision-making.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubscriptionError {
    /// Transient network or protocol error — may succeed on retry.
    Transient { message: String, code: Option<i32> },
    /// Permanent configuration or authentication error — must not retry.
    Permanent { message: String, code: Option<i32> },
    /// Rate-limited — wait before retry.
    RateLimited { message: String, wait_ms: u64 },
    /// Invalid symbol or subscription request.
    InvalidRequest { message: String },
    /// Unknown error.
    Unknown { message: String },
}

impl fmt::Display for SubscriptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transient { message, code } => {
                write!(f, "transient error (code={code:?}): {message}")
            }
            Self::Permanent { message, code } => {
                write!(f, "permanent error (code={code:?}): {message}")
            }
            Self::RateLimited { message, wait_ms } => {
                write!(f, "rate limited (wait={wait_ms}ms): {message}")
            }
            Self::InvalidRequest { message } => write!(f, "invalid request: {message}"),
            Self::Unknown { message } => write!(f, "unknown error: {message}"),
        }
    }
}

/// Whether and how long to wait before retrying a failed subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryDecision {
    /// Retry after the specified delay.
    RetryAfter { delay_ms: u64 },
    /// Do not retry — error is permanent.
    PermanentFailure,
    /// Subscription was successful, no retry needed.
    Success,
}

impl RetryDecision {
    pub fn should_retry(self) -> bool {
        matches!(self, Self::RetryAfter { .. })
    }

    pub fn delay_ms(self) -> Option<u64> {
        match self {
            Self::RetryAfter { delay_ms } => Some(delay_ms),
            _ => None,
        }
    }
}

/// Strategy for deciding whether and when to retry a failed subscription.
pub trait RetryPolicy: fmt::Debug {
    /// Given the error and current attempt number, return the retry decision.
    fn decide(&self, error: &SubscriptionError, attempt: u32) -> RetryDecision;
}

/// Deterministic exponential backoff retry policy.
#[derive(Debug, Clone, Copy)]
pub struct ExponentialBackoffRetry {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl ExponentialBackoffRetry {
    pub const fn new(max_attempts: u32, base_delay_ms: u64, max_delay_ms: u64) -> Self {
        Self {
            max_attempts,
            base_delay_ms,
            max_delay_ms,
        }
    }
}

impl Default for ExponentialBackoffRetry {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            base_delay_ms: 1_000,
            max_delay_ms: 30_000,
        }
    }
}

impl RetryPolicy for ExponentialBackoffRetry {
    fn decide(&self, error: &SubscriptionError, attempt: u32) -> RetryDecision {
        match error {
            SubscriptionError::Permanent { .. } | SubscriptionError::InvalidRequest { .. } => {
                RetryDecision::PermanentFailure
            }
            SubscriptionError::RateLimited { wait_ms, .. } => {
                if attempt > self.max_attempts {
                    return RetryDecision::PermanentFailure;
                }
                RetryDecision::RetryAfter {
                    delay_ms: (*wait_ms).min(self.max_delay_ms),
                }
            }
            SubscriptionError::Transient { .. } | SubscriptionError::Unknown { .. } => {
                if attempt > self.max_attempts {
                    return RetryDecision::PermanentFailure;
                }
                let delay = self
                    .base_delay_ms
                    .saturating_mul(1 << (attempt.saturating_sub(1)).min(31));
                RetryDecision::RetryAfter {
                    delay_ms: delay.min(self.max_delay_ms),
                }
            }
        }
    }
}

/// Retry state tracking for a single subscription.
#[derive(Debug, Clone)]
pub struct RetryState {
    pub attempt: u32,
    pub latest_error: Option<SubscriptionError>,
}

impl Default for RetryState {
    fn default() -> Self {
        Self::new()
    }
}

impl RetryState {
    pub fn new() -> Self {
        Self {
            attempt: 0,
            latest_error: None,
        }
    }

    /// Record an attempt outcome. Returns the retry decision.
    pub fn record_attempt(
        &mut self,
        error: &SubscriptionError,
        policy: &impl RetryPolicy,
    ) -> RetryDecision {
        self.attempt += 1;
        self.latest_error = Some(error.clone());
        policy.decide(error, self.attempt)
    }

    pub fn reset(&mut self) {
        self.attempt = 0;
        self.latest_error = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transient(msg: &str) -> SubscriptionError {
        SubscriptionError::Transient {
            message: msg.into(),
            code: None,
        }
    }

    #[test]
    fn transient_is_retryable_within_limits() {
        let policy = ExponentialBackoffRetry::default();
        let err = transient("timeout");
        assert!(policy.decide(&err, 1).should_retry());
        assert_eq!(policy.decide(&err, 1).delay_ms(), Some(1_000));
        assert!(policy.decide(&err, 2).should_retry());
        assert_eq!(policy.decide(&err, 2).delay_ms(), Some(2_000));
    }

    #[test]
    fn max_retry_reached() {
        let policy = ExponentialBackoffRetry::new(3, 1_000, 30_000);
        let err = transient("timeout");
        assert!(policy.decide(&err, 1).should_retry());
        assert!(policy.decide(&err, 2).should_retry());
        assert!(policy.decide(&err, 3).should_retry());
        assert_eq!(policy.decide(&err, 4), RetryDecision::PermanentFailure);
    }

    #[test]
    fn permanent_errors_never_retry() {
        let policy = ExponentialBackoffRetry::default();
        let err = SubscriptionError::Permanent {
            message: "auth failed".into(),
            code: None,
        };
        assert_eq!(policy.decide(&err, 1), RetryDecision::PermanentFailure);
    }

    #[test]
    fn invalid_request_never_retry() {
        let policy = ExponentialBackoffRetry::default();
        let err = SubscriptionError::InvalidRequest {
            message: "bad symbol".into(),
        };
        assert_eq!(policy.decide(&err, 1), RetryDecision::PermanentFailure);
    }

    #[test]
    fn rate_limited_waits_specified_time() {
        let policy = ExponentialBackoffRetry::default();
        let err = SubscriptionError::RateLimited {
            message: "too fast".into(),
            wait_ms: 5_000,
        };
        let decision = policy.decide(&err, 1);
        assert!(decision.should_retry());
        assert_eq!(decision.delay_ms(), Some(5_000));
    }

    #[test]
    fn rate_limited_exhausted() {
        let policy = ExponentialBackoffRetry::new(1, 1_000, 30_000);
        let err = SubscriptionError::RateLimited {
            message: "too fast".into(),
            wait_ms: 5_000,
        };
        assert!(policy.decide(&err, 1).should_retry());
        assert_eq!(policy.decide(&err, 2), RetryDecision::PermanentFailure);
    }

    #[test]
    fn retry_state_tracks_attempts() {
        let mut state = RetryState::new();
        let policy = ExponentialBackoffRetry::default();
        assert_eq!(state.attempt, 0);

        let decision = state.record_attempt(&transient("fail"), &policy);
        assert_eq!(state.attempt, 1);
        assert!(decision.should_retry());
        assert!(state.latest_error.is_some());

        // Reset clears state
        state.reset();
        assert_eq!(state.attempt, 0);
        assert!(state.latest_error.is_none());
    }

    #[test]
    fn backoff_delay_capped_at_max() {
        let policy = ExponentialBackoffRetry::new(10, 1_000, 5_000);
        let err = transient("timeout");
        // attempt 1: 1_000, attempt 2: 2_000, attempt 3: 4_000, attempt 4: 5_000 (capped)
        assert_eq!(policy.decide(&err, 1).delay_ms(), Some(1_000));
        assert_eq!(policy.decide(&err, 4).delay_ms(), Some(5_000));
        assert_eq!(policy.decide(&err, 10).delay_ms(), Some(5_000));
    }
}
