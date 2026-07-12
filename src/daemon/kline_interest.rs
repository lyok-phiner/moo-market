use std::collections::{HashMap, HashSet};

use crate::{
    api::{KlinePeriod, Security},
    daemon::SubscriberId,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KlineInterestKey {
    pub security: Security,
    pub period: KlinePeriod,
}

#[derive(Debug, Default)]
pub struct KlineInterestTable {
    by_key: HashMap<KlineInterestKey, HashSet<SubscriberId>>,
    by_subscriber: HashMap<SubscriberId, HashSet<KlineInterestKey>>,
}

impl KlineInterestTable {
    pub fn register(
        &mut self,
        subscriber: SubscriberId,
        security: Security,
        period: KlinePeriod,
    ) -> bool {
        let key = KlineInterestKey { security, period };
        self.by_key
            .entry(key.clone())
            .or_default()
            .insert(subscriber);
        self.by_subscriber
            .entry(subscriber)
            .or_default()
            .insert(key)
    }

    pub fn remove(&mut self, subscriber: SubscriberId, security: &Security, period: KlinePeriod) {
        let key = KlineInterestKey {
            security: security.clone(),
            period,
        };
        if let Some(keys) = self.by_subscriber.get_mut(&subscriber) {
            keys.remove(&key);
            if keys.is_empty() {
                self.by_subscriber.remove(&subscriber);
            }
        }
        if let Some(subscribers) = self.by_key.get_mut(&key) {
            subscribers.remove(&subscriber);
            if subscribers.is_empty() {
                self.by_key.remove(&key);
            }
        }
    }

    pub fn contains(
        &self,
        subscriber: SubscriberId,
        security: &Security,
        period: KlinePeriod,
    ) -> bool {
        self.by_subscriber.get(&subscriber).is_some_and(|keys| {
            keys.contains(&KlineInterestKey {
                security: security.clone(),
                period,
            })
        })
    }

    pub fn remove_all_for_subscriber(&mut self, subscriber: SubscriberId) -> Vec<KlineInterestKey> {
        let Some(keys) = self.by_subscriber.remove(&subscriber) else {
            return Vec::new();
        };
        let removed = keys.iter().cloned().collect();
        for key in keys {
            if let Some(subscribers) = self.by_key.get_mut(&key) {
                subscribers.remove(&subscriber);
                if subscribers.is_empty() {
                    self.by_key.remove(&key);
                }
            }
        }
        removed
    }

    pub fn subscribers_for_key(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) -> Vec<SubscriberId> {
        self.by_key
            .get(&KlineInterestKey {
                security: security.clone(),
                period,
            })
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
    }
}
