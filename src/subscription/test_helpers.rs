use std::cell::RefCell;
use std::sync::Arc;
use std::sync::Mutex;

use crate::subscription::subscription_contract::SubscriptionRequest;
use crate::subscription::subscription_error::{RetryDecision, RetryPolicy, SubscriptionError};
use crate::subscription::subscription_executor::{SubscriptionExecutor, SubscriptionOutcome};

/// Deterministic clock abstraction for testing time-dependent behavior.
pub trait Clock {
    fn now_ms(&self) -> u64;
}

/// Fake clock with explicit advance.
#[derive(Debug, Clone)]
pub struct FakeClock {
    now_ms: u64,
}

impl FakeClock {
    pub fn new(initial_ms: u64) -> Self {
        Self { now_ms: initial_ms }
    }
    pub fn advance(&mut self, ms: u64) {
        self.now_ms = self.now_ms.saturating_add(ms);
    }
    pub fn set(&mut self, ms: u64) {
        self.now_ms = ms;
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now_ms
    }
}

/// Executor that records every call through a predetermined sequence of outcomes.
#[derive(Debug, Clone)]
pub struct RecordingSubscriptionExecutor {
    outcomes: Vec<SubscriptionOutcome>,
    index: RefCell<usize>,
}

impl RecordingSubscriptionExecutor {
    pub fn new(outcomes: Vec<SubscriptionOutcome>) -> Self {
        Self {
            outcomes,
            index: RefCell::new(0),
        }
    }

    pub fn always(outcome: SubscriptionOutcome) -> Self {
        Self {
            outcomes: vec![outcome],
            index: RefCell::new(0),
        }
    }
}

impl SubscriptionExecutor for RecordingSubscriptionExecutor {
    fn execute(&self, _request: &SubscriptionRequest) -> SubscriptionOutcome {
        let mut idx = self.index.borrow_mut();
        let outcome = if *idx >= self.outcomes.len() {
            *self.outcomes.last().unwrap_or(&SubscriptionOutcome::Failed)
        } else {
            let result = self.outcomes[*idx];
            *idx += 1;
            result
        };
        outcome
    }
}

/// Records test events for later verification. Thread-safe via Arc<Mutex<>>.
#[derive(Debug, Clone)]
pub struct TestEventRecorder {
    events: Arc<Mutex<Vec<String>>>,
}

impl TestEventRecorder {
    pub fn new() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }
    pub fn record(&self, event: impl Into<String>) {
        if let Ok(mut events) = self.events.lock() {
            events.push(event.into());
        }
    }
    pub fn events(&self) -> Vec<String> {
        self.events.lock().map(|e| e.clone()).unwrap_or_default()
    }
    pub fn clear(&self) {
        if let Ok(mut events) = self.events.lock() {
            events.clear();
        }
    }
    pub fn len(&self) -> usize {
        self.events.lock().map(|e| e.len()).unwrap_or(0)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for TestEventRecorder {
    fn default() -> Self {
        Self::new()
    }
}

/// A fake executor with configurable fail-then-succeed behavior.
#[derive(Debug, Clone)]
pub struct FakeSubscriptionExecutor {
    pub fail_count: u32,
    attempts: RefCell<u32>,
    shared_recorder: Option<Arc<Mutex<TestEventRecorder>>>,
}

impl FakeSubscriptionExecutor {
    pub fn new(fail_count: u32) -> Self {
        Self {
            fail_count,
            attempts: RefCell::new(0),
            shared_recorder: None,
        }
    }

    pub fn with_recorder(recorder: TestEventRecorder) -> Self {
        Self {
            fail_count: 0,
            attempts: RefCell::new(0),
            shared_recorder: Some(Arc::new(Mutex::new(recorder))),
        }
    }
}

impl SubscriptionExecutor for FakeSubscriptionExecutor {
    fn execute(&self, _request: &SubscriptionRequest) -> SubscriptionOutcome {
        let mut att = self.attempts.borrow_mut();
        *att += 1;
        if let Some(ref shared) = self.shared_recorder {
            if let Ok(rec) = shared.lock() {
                rec.record(format!("execute_attempt={}", *att));
            }
        }
        if *att <= self.fail_count {
            SubscriptionOutcome::Failed
        } else {
            SubscriptionOutcome::Subscribed
        }
    }
}

/// A deterministic retry policy for testing with fixed delays.
#[derive(Debug, Clone, Copy)]
pub struct FixedDelayRetry {
    pub max_attempts: u32,
    pub delay_ms: u64,
}

impl RetryPolicy for FixedDelayRetry {
    fn decide(&self, error: &SubscriptionError, attempt: u32) -> RetryDecision {
        if attempt > self.max_attempts {
            return RetryDecision::PermanentFailure;
        }
        match error {
            SubscriptionError::Permanent { .. } | SubscriptionError::InvalidRequest { .. } => {
                RetryDecision::PermanentFailure
            }
            _ => RetryDecision::RetryAfter {
                delay_ms: self.delay_ms,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;
    use crate::Security;

    fn req() -> SubscriptionRequest {
        SubscriptionRequest::new(Security::new(Market::Us, "AAPL"))
    }

    #[test]
    fn fake_clock_advances() {
        let mut c = FakeClock::new(1000);
        assert_eq!(c.now_ms(), 1000);
        c.advance(500);
        assert_eq!(c.now_ms(), 1500);
        c.set(0);
        assert_eq!(c.now_ms(), 0);
    }

    #[test]
    fn recording_executor_tracks_outcomes() {
        let e = RecordingSubscriptionExecutor::new(vec![
            SubscriptionOutcome::Failed,
            SubscriptionOutcome::Failed,
            SubscriptionOutcome::Subscribed,
        ]);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Failed);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Failed);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Subscribed);
    }

    #[test]
    fn recording_executor_reuses_last() {
        let e = RecordingSubscriptionExecutor::always(SubscriptionOutcome::Subscribed);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Subscribed);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Subscribed);
    }

    #[test]
    fn fake_executor_fails_then_succeeds() {
        let e = FakeSubscriptionExecutor::new(2);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Failed);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Failed);
        assert_eq!(e.execute(&req()), SubscriptionOutcome::Subscribed);
    }

    #[test]
    fn test_event_recorder_works() {
        let r = TestEventRecorder::new();
        assert!(r.is_empty());
        r.record("a");
        r.record("b");
        assert_eq!(r.len(), 2);
        assert_eq!(r.events(), vec!["a", "b"]);
        r.clear();
        assert!(r.is_empty());
    }

    #[test]
    fn fixed_delay_retry() {
        let p = FixedDelayRetry {
            max_attempts: 3,
            delay_ms: 100,
        };
        let err = SubscriptionError::Transient {
            message: "t".into(),
            code: None,
        };
        assert!(p.decide(&err, 1).should_retry());
        assert_eq!(p.decide(&err, 4), RetryDecision::PermanentFailure);
    }
}
