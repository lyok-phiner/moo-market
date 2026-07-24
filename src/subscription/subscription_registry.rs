use std::collections::HashMap;

use crate::subscription::subscription_contract::{
    SubscriptionHandle, SubscriptionId, SubscriptionRequest,
};
use crate::subscription::subscription_state::SubscriptionState;
use crate::Security;

/// Owns all active subscription handles and their state transitions.
/// Contains no OpenD SDK types, no callback code, and no reconnect logic.
#[derive(Debug, Clone)]
pub struct SubscriptionRegistry {
    subscriptions: HashMap<Security, SubscriptionRequest>,
    handles: HashMap<SubscriptionId, Security>,
}

impl Default for SubscriptionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SubscriptionRegistry {
    pub fn new() -> Self {
        Self {
            subscriptions: HashMap::new(),
            handles: HashMap::new(),
        }
    }

    /// Create a new subscription request. Rejects if already active/pending.
    pub fn subscribe_request(
        &mut self,
        security: Security,
    ) -> Result<SubscriptionHandle, &'static str> {
        if let Some(existing) = self.subscriptions.get(&security) {
            if !existing.state.can_subscribe() {
                return Err("already subscribed or pending");
            }
        }
        let mut request = SubscriptionRequest::new(security.clone());
        request.state = SubscriptionState::Pending;
        let handle = SubscriptionHandle::new(request.id);
        self.handles.insert(request.id, security.clone());
        self.subscriptions.insert(security, request);
        Ok(handle)
    }

    /// Transition a subscription from Pending to Active.
    pub fn activate(&mut self, security: &Security) -> Result<(), &'static str> {
        let entry = self
            .subscriptions
            .get_mut(security)
            .ok_or("subscription not found")?;
        if entry.state != SubscriptionState::Pending {
            return Err("subscription is not pending");
        }
        entry.state = SubscriptionState::Active;
        Ok(())
    }

    /// Cancel (release) an active subscription back to Idle/Released.
    pub fn cancel_request(&mut self, security: &Security) -> Result<(), &'static str> {
        let entry = self
            .subscriptions
            .get_mut(security)
            .ok_or("subscription not found")?;
        match entry.state {
            SubscriptionState::Pending => {
                entry.state = SubscriptionState::Failed;
                Ok(())
            }
            SubscriptionState::Active => {
                entry.state = SubscriptionState::Released;
                self.handles.retain(|_, s| s != security);
                Ok(())
            }
            _ => Err("subscription is not cancellable in current state"),
        }
    }

    pub fn state(&self, security: &Security) -> Option<SubscriptionState> {
        self.subscriptions.get(security).map(|r| r.state)
    }

    pub fn is_active(&self, security: &Security) -> bool {
        self.state(security) == Some(SubscriptionState::Active)
    }

    pub fn len(&self) -> usize {
        self.subscriptions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.subscriptions.is_empty()
    }

    pub fn active_subscriptions(&self) -> Vec<&Security> {
        self.subscriptions
            .iter()
            .filter_map(|(s, r)| r.state.is_active().then_some(s))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

    fn aapl() -> Security {
        Security::new(Market::Us, "AAPL")
    }
    fn qqq() -> Security {
        Security::new(Market::Us, "QQQ")
    }

    #[test]
    fn new_registry_is_empty() {
        let r = SubscriptionRegistry::new();
        assert!(r.is_empty());
    }

    #[test]
    fn subscribe_then_activate() {
        let mut r = SubscriptionRegistry::new();
        let _handle = r.subscribe_request(aapl()).unwrap();
        assert_eq!(r.state(&aapl()), Some(SubscriptionState::Pending));
        assert!(r.activate(&aapl()).is_ok());
        assert_eq!(r.state(&aapl()), Some(SubscriptionState::Active));
        assert!(r.is_active(&aapl()));
        assert_eq!(r.active_subscriptions().len(), 1);
    }

    #[test]
    fn double_subscribe_rejected() {
        let mut r = SubscriptionRegistry::new();
        let _ = r.subscribe_request(aapl()).unwrap();
        assert!(r.subscribe_request(aapl()).is_err());
    }

    #[test]
    fn cancel_pending_sets_failed() {
        let mut r = SubscriptionRegistry::new();
        let _ = r.subscribe_request(aapl()).unwrap();
        assert!(r.cancel_request(&aapl()).is_ok());
        assert_eq!(r.state(&aapl()), Some(SubscriptionState::Failed));
    }

    #[test]
    fn cancel_active_sets_released() {
        let mut r = SubscriptionRegistry::new();
        let _ = r.subscribe_request(aapl()).unwrap();
        r.activate(&aapl()).unwrap();
        assert!(r.cancel_request(&aapl()).is_ok());
        assert_eq!(r.state(&aapl()), Some(SubscriptionState::Released));
    }

    #[test]
    fn cancel_nonexistent_fails() {
        let mut r = SubscriptionRegistry::new();
        assert!(r.cancel_request(&aapl()).is_err());
    }

    #[test]
    fn multiple_symbols_tracked_separately() {
        let mut r = SubscriptionRegistry::new();
        let _ = r.subscribe_request(aapl()).unwrap();
        let _ = r.subscribe_request(qqq()).unwrap();
        assert_eq!(r.len(), 2);
        assert!(!r.is_active(&aapl()));
        assert!(!r.is_active(&qqq()));
    }

    #[test]
    fn active_list_returns_only_active() {
        let mut r = SubscriptionRegistry::new();
        let _ = r.subscribe_request(aapl()).unwrap();
        let _ = r.subscribe_request(qqq()).unwrap();
        r.activate(&aapl()).unwrap();
        let active: Vec<&str> = r
            .active_subscriptions()
            .iter()
            .map(|s| s.code.as_str())
            .collect();
        assert_eq!(active, vec!["AAPL"]);
    }
}
