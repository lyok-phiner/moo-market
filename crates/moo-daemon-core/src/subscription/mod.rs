//! RS1m Phase 4.2 — Subscription Lifecycle.
//!
//! Phase 4.2.1: Contracts & State Model (state, contracts, registry).
//! Phase 4.2.2: Request Lifecycle (queue, executor trait, transitions).

pub mod resubscription_planner;
pub mod subscription_contract;
pub mod subscription_error;
pub mod subscription_executor;
pub mod subscription_queue;
pub mod subscription_registry;
pub mod subscription_state;

pub use resubscription_planner::{ResubscriptionPlan, ResubscriptionPlanner, SubscriptionSnapshot};
pub use subscription_contract::*;
pub use subscription_error::{
    ExponentialBackoffRetry, RetryDecision, RetryPolicy, RetryState, SubscriptionError,
};
pub use subscription_executor::{
    NoopSubscriptionExecutor, SubscriptionExecutor, SubscriptionOutcome,
};
pub use subscription_queue::SubscriptionRequestQueue;
pub use subscription_registry::SubscriptionRegistry;
pub use subscription_state::SubscriptionState;

pub mod test_helpers;
pub use test_helpers::{
    Clock, FakeClock, FakeSubscriptionExecutor, FixedDelayRetry, RecordingSubscriptionExecutor,
    TestEventRecorder,
};
