use crate::subscription::subscription_contract::SubscriptionRequest;
use crate::subscription::subscription_registry::SubscriptionRegistry;
use crate::subscription::subscription_state::SubscriptionState;

/// Immutable snapshot of active subscriptions at a point in time.
/// Used to rebuild subscriptions after reconnection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionSnapshot {
    /// Active subscriptions sorted by a stable key (security code) for deterministic replay.
    pub active: Vec<SubscriptionRequest>,
}

impl SubscriptionSnapshot {
    /// Capture a snapshot of all Active subscriptions from the registry.
    pub fn capture(registry: &SubscriptionRegistry) -> Self {
        let mut active: Vec<SubscriptionRequest> = registry
            .subscriptions()
            .iter()
            .filter(|(_, req)| req.state == SubscriptionState::Active)
            .map(|(_, req)| req.clone())
            .collect();
        // Deterministic order: sort by symbol code
        active.sort_by(|a, b| a.security.code.cmp(&b.security.code));
        Self { active }
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn len(&self) -> usize {
        self.active.len()
    }
}

/// Result of planning a resubscription round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResubscriptionPlan {
    /// Subscriptions to restore (in deterministic order).
    pub to_restore: Vec<SubscriptionRequest>,
    /// Subscriptions that were already present in the registry before planning.
    pub already_present: usize,
}

/// Plans which subscriptions need to be re-created after reconnection.
/// Does not execute any OpenD calls.
#[derive(Debug, Clone)]
pub struct ResubscriptionPlanner;

impl ResubscriptionPlanner {
    /// Generate a restore plan from a snapshot, ensuring no duplicates in the registry.
    /// Subscriptions already present in the registry with `Pending` or `Active` state
    /// are skipped.
    pub fn plan(
        &self,
        snapshot: &SubscriptionSnapshot,
        registry: &SubscriptionRegistry,
    ) -> ResubscriptionPlan {
        let mut to_restore = Vec::new();
        let mut already_present = 0;

        for req in &snapshot.active {
            match registry.state(&req.security) {
                Some(s) if !s.can_subscribe() => {
                    // Already active or pending — skip
                    already_present += 1;
                }
                _ => {
                    to_restore.push(req.clone());
                }
            }
        }

        ResubscriptionPlan {
            to_restore,
            already_present,
        }
    }

    /// Execute the plan: enqueue each subscription to restore through the queue.
    /// Returns the number of successfully enqueued requests.
    pub fn execute(
        &self,
        plan: &ResubscriptionPlan,
        registry: &mut SubscriptionRegistry,
        queue: &mut crate::subscription::subscription_queue::SubscriptionRequestQueue,
    ) -> usize {
        let mut enqueued = 0;
        for req in &plan.to_restore {
            if queue.enqueue(registry, req.security.clone()).is_ok() {
                enqueued += 1;
            }
        }
        enqueued
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscription::SubscriptionRequestQueue;
    use crate::Market;
    use crate::Security;

    fn sec(code: &str) -> Security {
        Security::new(Market::Us, code)
    }

    #[test]
    fn empty_snapshot() {
        let registry = SubscriptionRegistry::new();
        let snapshot = SubscriptionSnapshot::capture(&registry);
        assert!(snapshot.is_empty());
        assert_eq!(snapshot.len(), 0);
    }

    #[test]
    fn single_active_subscription_is_captured() {
        let mut registry = SubscriptionRegistry::new();
        registry.subscribe_request(sec("AAPL")).unwrap();
        registry.activate(&sec("AAPL")).unwrap();

        let snapshot = SubscriptionSnapshot::capture(&registry);
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot.active[0].security.code, "AAPL");
    }

    #[test]
    fn only_active_subscriptions_are_captured() {
        let mut registry = SubscriptionRegistry::new();
        registry.subscribe_request(sec("AAPL")).unwrap(); // Pending
        registry.subscribe_request(sec("QQQ")).unwrap();
        registry.activate(&sec("QQQ")).unwrap(); // Active
        registry.subscribe_request(sec("SPY")).unwrap();
        registry.activate(&sec("SPY")).unwrap(); // Active
        registry.cancel_request(&sec("SPY")).unwrap(); // Released

        let snapshot = SubscriptionSnapshot::capture(&registry);
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot.active[0].security.code, "QQQ");
    }

    #[test]
    fn deterministic_order() {
        let mut registry = SubscriptionRegistry::new();
        registry.subscribe_request(sec("QQQ")).unwrap();
        registry.activate(&sec("QQQ")).unwrap();
        registry.subscribe_request(sec("AAPL")).unwrap();
        registry.activate(&sec("AAPL")).unwrap();
        registry.subscribe_request(sec("SPY")).unwrap();
        registry.activate(&sec("SPY")).unwrap();

        let snapshot = SubscriptionSnapshot::capture(&registry);
        assert_eq!(snapshot.len(), 3);
        let codes: Vec<&str> = snapshot
            .active
            .iter()
            .map(|r| r.security.code.as_str())
            .collect();
        assert_eq!(codes, vec!["AAPL", "QQQ", "SPY"]);
    }

    #[test]
    fn plan_skips_already_present() {
        let mut registry = SubscriptionRegistry::new();
        registry.subscribe_request(sec("AAPL")).unwrap();
        registry.activate(&sec("AAPL")).unwrap();
        let snapshot = SubscriptionSnapshot::capture(&registry);

        // Registry already has AAPL as Active — plan should skip it
        let planner = ResubscriptionPlanner;
        let plan = planner.plan(&snapshot, &registry);
        assert_eq!(plan.already_present, 1);
        assert!(plan.to_restore.is_empty());
    }

    #[test]
    fn plan_adds_missing_subscriptions() {
        let snapshot = {
            let mut r = SubscriptionRegistry::new();
            r.subscribe_request(sec("AAPL")).unwrap();
            r.activate(&sec("AAPL")).unwrap();
            SubscriptionSnapshot::capture(&r)
        };

        // Fresh registry has no subscriptions — plan should include AAPL
        let fresh_registry = SubscriptionRegistry::new();
        let planner = ResubscriptionPlanner;
        let plan = planner.plan(&snapshot, &fresh_registry);
        assert_eq!(plan.to_restore.len(), 1);
        assert_eq!(plan.to_restore[0].security.code, "AAPL");
    }

    #[test]
    fn multi_symbol_restore_deterministic() {
        let snapshot = {
            let mut r = SubscriptionRegistry::new();
            r.subscribe_request(sec("QQQ")).unwrap();
            r.activate(&sec("QQQ")).unwrap();
            r.subscribe_request(sec("AAPL")).unwrap();
            r.activate(&sec("AAPL")).unwrap();
            SubscriptionSnapshot::capture(&r)
        };

        let registry = SubscriptionRegistry::new();
        let planner = ResubscriptionPlanner;
        let plan = planner.plan(&snapshot, &registry);
        assert_eq!(plan.to_restore.len(), 2);
        let codes: Vec<&str> = plan
            .to_restore
            .iter()
            .map(|r| r.security.code.as_str())
            .collect();
        assert_eq!(codes, vec!["AAPL", "QQQ"]); // deterministic order (sorted by code)
    }

    #[test]
    fn execute_plan_enqueues_requests() {
        let snapshot = {
            let mut r = SubscriptionRegistry::new();
            r.subscribe_request(sec("AAPL")).unwrap();
            r.activate(&sec("AAPL")).unwrap();
            SubscriptionSnapshot::capture(&r)
        };

        let mut registry = SubscriptionRegistry::new();
        let mut queue = SubscriptionRequestQueue::new();
        let planner = ResubscriptionPlanner;
        let plan = planner.plan(&snapshot, &registry);

        let enqueued = planner.execute(&plan, &mut registry, &mut queue);
        assert_eq!(enqueued, 1);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.peek().unwrap().security.code, "AAPL");
    }

    #[test]
    fn duplicate_restore_suppression() {
        let snapshot = {
            let mut r = SubscriptionRegistry::new();
            r.subscribe_request(sec("AAPL")).unwrap();
            r.activate(&sec("AAPL")).unwrap();
            SubscriptionSnapshot::capture(&r)
        };

        let mut registry = SubscriptionRegistry::new();
        let mut queue = SubscriptionRequestQueue::new();
        let planner = ResubscriptionPlanner;

        // First restore
        let plan1 = planner.plan(&snapshot, &registry);
        assert_eq!(plan1.to_restore.len(), 1);
        planner.execute(&plan1, &mut registry, &mut queue);
        queue.dequeue(); // simulate processing

        // After processing, AAPL should be Active in registry
        registry.activate(&sec("AAPL")).unwrap();

        // Second restore — AAPL is already active, should be skipped
        let plan2 = planner.plan(&snapshot, &registry);
        assert!(plan2.to_restore.is_empty());
        assert_eq!(plan2.already_present, 1);
    }
}
