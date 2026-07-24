//! RS1m Phase 4.2 — Subscription Lifecycle.
//!
//! Phase 4.2.1: Contracts & State Model (state, contracts, registry).
//! Phase 4.2.2: Request Lifecycle (queue, executor trait, transitions).

pub mod subscription_contract;
pub mod subscription_executor;
pub mod subscription_queue;
pub mod subscription_registry;
pub mod subscription_state;

pub use subscription_contract::{SubscriptionHandle, SubscriptionId, SubscriptionRequest};
pub use subscription_executor::{
    NoopSubscriptionExecutor, SubscriptionExecutor, SubscriptionOutcome,
};
pub use subscription_queue::SubscriptionRequestQueue;
pub use subscription_registry::SubscriptionRegistry;
pub use subscription_state::SubscriptionState;
