use std::{collections::HashSet, sync::Arc};

use tokio::sync::Mutex;

use crate::daemon::{SubscriberId, SubscriptionKey};
use moo::{MooError, Security, SubType};
use moo_subscription_runtime::SubscriptionControlCapability;

pub(crate) async fn record_interests(
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    securities: &[Security],
    sub_types: &[SubType],
) {
    let mut interests = interests.lock().await;
    for security in securities {
        for sub_type in sub_types {
            interests.insert(SubscriptionKey::new(security.clone(), *sub_type));
        }
    }
}

pub(crate) async fn unsubscribe_interests(
    subscription_capability: &dyn SubscriptionControlCapability,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    securities: &[Security],
    sub_types: &[SubType],
) -> Result<(), MooError> {
    for security in securities {
        for sub_type in sub_types {
            subscription_capability
                .unsubscribe(subscriber_id, security.clone(), *sub_type)
                .await
                .map_err(|err| MooError::Internal(err.to_string()))?;
            interests
                .lock()
                .await
                .remove(&SubscriptionKey::new(security.clone(), *sub_type));
        }
    }
    Ok(())
}
