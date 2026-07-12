use std::{collections::HashSet, sync::Arc};

use tokio::sync::Mutex;

use crate::{
    daemon::{DaemonService, SubscriberId, SubscriptionKey},
    MooError, Security, SubType,
};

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
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    securities: &[Security],
    sub_types: &[SubType],
) -> Result<(), MooError> {
    for security in securities {
        for sub_type in sub_types {
            service
                .unsubscribe(subscriber_id, security, *sub_type)
                .await?;
            interests
                .lock()
                .await
                .remove(&SubscriptionKey::new(security.clone(), *sub_type));
        }
    }
    Ok(())
}
