use std::collections::{HashMap, HashSet};

use moo_domain::{Security, SubType};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct SubscriberId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SubscriptionKey {
    pub security: Security,
    pub sub_type: SubType,
}

impl SubscriptionKey {
    pub fn new(security: Security, sub_type: SubType) -> Self {
        Self { security, sub_type }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersistedSubscription {
    pub security: Security,
    pub sub_type: SubType,
}

#[derive(Debug, Default, Clone)]
pub struct SubscriptionTable {
    by_key: HashMap<SubscriptionKey, HashSet<SubscriberId>>,
    by_subscriber: HashMap<SubscriberId, HashSet<SubscriptionKey>>,
}

impl SubscriptionTable {
    pub fn add_interest(
        &mut self,
        subscriber: SubscriberId,
        security: Security,
        sub_type: SubType,
    ) -> bool {
        let key = SubscriptionKey::new(security, sub_type);
        let entry = self.by_key.entry(key.clone()).or_default();
        let was_empty = entry.is_empty();
        entry.insert(subscriber);
        self.by_subscriber
            .entry(subscriber)
            .or_default()
            .insert(key);
        was_empty
    }

    pub fn remove_interest(
        &mut self,
        subscriber: SubscriberId,
        security: &Security,
        sub_type: SubType,
    ) -> bool {
        let key = SubscriptionKey::new(security.clone(), sub_type);
        if let Some(keys) = self.by_subscriber.get_mut(&subscriber) {
            keys.remove(&key);
            if keys.is_empty() {
                self.by_subscriber.remove(&subscriber);
            }
        }
        let Some(subscribers) = self.by_key.get_mut(&key) else {
            return false;
        };
        subscribers.remove(&subscriber);
        let is_empty = subscribers.is_empty();
        if is_empty {
            self.by_key.remove(&key);
        }
        is_empty
    }

    pub fn remove_all_for_subscriber(&mut self, subscriber: SubscriberId) -> Vec<SubscriptionKey> {
        let Some(keys) = self.by_subscriber.remove(&subscriber) else {
            return Vec::new();
        };
        let mut emptied = Vec::new();
        for key in keys {
            if let Some(subscribers) = self.by_key.get_mut(&key) {
                subscribers.remove(&subscriber);
                if subscribers.is_empty() {
                    emptied.push(key.clone());
                }
            }
        }
        for key in &emptied {
            self.by_key.remove(key);
        }
        emptied
    }

    pub fn subscribers_for(&self, security: &Security, sub_type: SubType) -> Vec<SubscriberId> {
        let key = SubscriptionKey::new(security.clone(), sub_type);
        self.by_key
            .get(&key)
            .map(|subscribers| subscribers.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn is_interested(&self, security: &Security, sub_type: SubType) -> bool {
        !self.subscribers_for(security, sub_type).is_empty()
    }

    pub fn persisted_subscriptions(&self) -> Vec<PersistedSubscription> {
        self.by_key
            .keys()
            .map(|key| PersistedSubscription {
                security: key.security.clone(),
                sub_type: key.sub_type,
            })
            .collect()
    }

    pub fn keys(&self) -> Vec<SubscriptionKey> {
        self.by_key.keys().cloned().collect()
    }
}
