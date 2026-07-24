//! RS1m Phase 4.2.1 — Subscription Contracts & State Model.
//!
//! Domain contracts for subscription lifecycle. Contains no OpenD SDK calls,
//! no callback registration, no reconnect logic, and no SessionCache dependency.

pub mod subscription_contract;
pub mod subscription_registry;
pub mod subscription_state;

pub use subscription_contract::{SubscriptionHandle, SubscriptionId, SubscriptionRequest};
pub use subscription_registry::SubscriptionRegistry;
pub use subscription_state::SubscriptionState;
