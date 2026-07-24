use crate::subscription::subscription_contract::SubscriptionRequest;

/// Outcome of executing a single subscription request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionOutcome {
    Subscribed,
    Unsubscribed,
    Failed,
}

/// Interface for executing subscription requests against the data provider.
/// Implementations handle the actual OpenD subscribe/unsubscribe protocol.
/// This trait contains no SessionCache, Calculator, or TUI dependency.
pub trait SubscriptionExecutor: std::fmt::Debug {
    /// Execute the subscription request synchronously.
    /// Returns `Subscribed` on success, `Failed` on error.
    fn execute(&self, request: &SubscriptionRequest) -> SubscriptionOutcome;
}

/// A no-op executor used for testing or when subscriptions are disabled.
#[derive(Debug, Clone, Copy)]
pub struct NoopSubscriptionExecutor;

impl SubscriptionExecutor for NoopSubscriptionExecutor {
    fn execute(&self, _request: &SubscriptionRequest) -> SubscriptionOutcome {
        SubscriptionOutcome::Subscribed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;
    use crate::Security;

    #[test]
    fn noop_executor_always_subscribed() {
        let executor = NoopSubscriptionExecutor;
        let req = SubscriptionRequest::new(Security::new(Market::Us, "AAPL"));
        assert_eq!(executor.execute(&req), SubscriptionOutcome::Subscribed);
    }

    #[test]
    fn executor_accepts_subscribe_and_unsubscribe_outcomes() {
        let executor = NoopSubscriptionExecutor;
        let req = SubscriptionRequest::new(Security::new(Market::Us, "QQQ"));
        let outcome = executor.execute(&req);
        assert!(matches!(outcome, SubscriptionOutcome::Subscribed));
    }
}
