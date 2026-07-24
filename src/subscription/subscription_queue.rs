use std::collections::VecDeque;

use crate::subscription::subscription_contract::SubscriptionRequest;
use crate::subscription::subscription_registry::SubscriptionRegistry;
use crate::Security;

/// FIFO queue of pending subscription requests. Contains no OpenD SDK types.
#[derive(Debug, Clone)]
pub struct SubscriptionRequestQueue {
    pending: VecDeque<SubscriptionRequest>,
}

impl Default for SubscriptionRequestQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl SubscriptionRequestQueue {
    pub fn new() -> Self {
        Self {
            pending: VecDeque::new(),
        }
    }

    /// Enqueue a request. Returns the request on success.
    pub fn enqueue(
        &mut self,
        registry: &mut SubscriptionRegistry,
        security: Security,
    ) -> Result<SubscriptionRequest, &'static str> {
        match registry.state(&security) {
            Some(s) if !s.can_subscribe() => return Err("already subscribed or pending"),
            _ => {}
        }
        if self.pending.iter().any(|r| r.security == security) {
            return Err("already queued");
        }
        let request = registry.subscribe_request(security)?;
        self.pending.push_back(request.clone());
        Ok(request)
    }

    /// Pop the next pending request for execution.
    pub fn dequeue(&mut self) -> Option<SubscriptionRequest> {
        self.pending.pop_front()
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
    pub fn peek(&self) -> Option<&SubscriptionRequest> {
        self.pending.front()
    }

    /// Cancel a queued request (mark as failed in registry, remove from queue).
    pub fn cancel(
        &mut self,
        registry: &mut SubscriptionRegistry,
        security: &Security,
    ) -> Result<(), &'static str> {
        let pos = self.pending.iter().position(|r| r.security == *security);
        if let Some(idx) = pos {
            self.pending.remove(idx);
        }
        registry.cancel_request(security)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscription::subscription_state::SubscriptionState;
    use crate::Market;

    fn sec(code: &str) -> Security {
        Security::new(Market::Us, code)
    }

    #[test]
    fn new_queue_is_empty() {
        let q = SubscriptionRequestQueue::new();
        assert!(q.is_empty());
        assert_eq!(q.len(), 0);
    }

    #[test]
    fn enqueue_and_dequeue_fifo() {
        let mut q = SubscriptionRequestQueue::new();
        let mut r = SubscriptionRegistry::new();
        let req1 = q.enqueue(&mut r, sec("AAPL")).unwrap();
        let req2 = q.enqueue(&mut r, sec("QQQ")).unwrap();
        assert_eq!(q.len(), 2);
        assert_eq!(q.dequeue().unwrap().id, req1.id);
        assert_eq!(q.dequeue().unwrap().id, req2.id);
        assert!(q.is_empty());
    }

    #[test]
    fn duplicate_security_rejected() {
        let mut q = SubscriptionRequestQueue::new();
        let mut r = SubscriptionRegistry::new();
        assert!(q.enqueue(&mut r, sec("AAPL")).is_ok());
        assert!(q.enqueue(&mut r, sec("AAPL")).is_err());
    }

    #[test]
    fn cancel_queued_removes_from_queue() {
        let mut q = SubscriptionRequestQueue::new();
        let mut r = SubscriptionRegistry::new();
        let _ = q.enqueue(&mut r, sec("AAPL")).unwrap();
        assert_eq!(q.len(), 1);
        q.cancel(&mut r, &sec("AAPL")).unwrap();
        assert_eq!(q.len(), 0);
        assert_eq!(r.state(&sec("AAPL")), Some(SubscriptionState::Failed));
    }

    #[test]
    fn multi_symbol_isolation() {
        let mut q = SubscriptionRequestQueue::new();
        let mut r = SubscriptionRegistry::new();
        assert!(q.enqueue(&mut r, sec("AAPL")).is_ok());
        assert!(q.enqueue(&mut r, sec("QQQ")).is_ok());
        assert!(q.enqueue(&mut r, sec("SPY")).is_ok());
        assert_eq!(q.len(), 3);
        let d1 = q.dequeue().unwrap();
        let d2 = q.dequeue().unwrap();
        let d3 = q.dequeue().unwrap();
        assert_ne!(d1.id, d2.id);
        assert_ne!(d2.id, d3.id);
    }

    #[test]
    fn queue_empty_after_drain() {
        let mut q = SubscriptionRequestQueue::new();
        let mut r = SubscriptionRegistry::new();
        let _ = q.enqueue(&mut r, sec("AAPL")).unwrap();
        let _ = q.dequeue();
        assert!(q.dequeue().is_none());
        assert!(q.is_empty());
    }
}
