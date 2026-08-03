use crate::daemon::persistence;
use moo::MooError;
use moo_subscription_runtime::PersistedSubscription;

use super::{service_status::union_subscription_keys, DaemonService};

impl DaemonService {
    pub async fn persist_current_subscriptions(&self) -> Result<(), MooError> {
        let entries = {
            let inner = self.inner.lock().await;
            union_subscription_keys(&inner)
                .into_iter()
                .map(|key| PersistedSubscription {
                    security: key.security,
                    sub_type: key.sub_type,
                })
                .collect::<Vec<_>>()
        };
        persistence::write_subscriptions(&self.persistence_path, &entries)
    }

    pub fn load_persisted_subscriptions(
        path: impl AsRef<std::path::Path>,
    ) -> Result<Vec<PersistedSubscription>, MooError> {
        persistence::read_subscriptions(path)
    }
}
