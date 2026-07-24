use std::sync::atomic::{AtomicU64, Ordering};

use crate::subscription::subscription_state::SubscriptionState;
use crate::Security;

static NEXT_SUB_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubscriptionId(u64);

impl SubscriptionId {
    pub fn next() -> Self {
        Self(NEXT_SUB_ID.fetch_add(1, Ordering::Relaxed))
    }
}

impl std::fmt::Display for SubscriptionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sub#{}", self.0)
    }
}

/// Request to subscribe to one symbol.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SubscriptionRequest {
    pub id: SubscriptionId,
    pub security: Security,
    pub state: SubscriptionState,
}

impl SubscriptionRequest {
    pub fn new(security: Security) -> Self {
        Self {
            id: SubscriptionId::next(),
            security,
            state: SubscriptionState::Idle,
        }
    }

    pub fn with_state(security: Security, state: SubscriptionState) -> Self {
        Self {
            id: SubscriptionId::next(),
            security,
            state,
        }
    }
}

/// Handle returned when a subscription is created.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SubscriptionHandle {
    pub id: SubscriptionId,
}

impl SubscriptionHandle {
    pub fn new(id: SubscriptionId) -> Self {
        Self { id }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

    #[test]
    fn ids_are_unique() {
        assert_ne!(SubscriptionId::next(), SubscriptionId::next());
    }

    #[test]
    fn request_creates_idle_state() {
        let req = SubscriptionRequest::new(Security::new(Market::Us, "AAPL"));
        assert_eq!(req.state, SubscriptionState::Idle);
        assert_eq!(req.security.code, "AAPL");
    }

    #[test]
    fn handle_preserves_id() {
        let req = SubscriptionRequest::new(Security::new(Market::Us, "QQQ"));
        let handle = SubscriptionHandle::new(req.id);
        assert_eq!(handle.id, req.id);
    }
}
