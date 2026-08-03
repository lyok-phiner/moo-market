use std::sync::Arc;

use tokio::{sync::Mutex, task::JoinHandle, time::Duration};

use crate::daemon::DaemonQuoteClient;
use moo_subscription_runtime::SubscriptionKey;

use super::Inner;

#[rustfmt::skip]
pub(super) async fn spawn_delayed_unsubscribe(
    client: Arc<dyn DaemonQuoteClient>, inner: Arc<Mutex<Inner>>, key: SubscriptionKey, delay: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        {
            let inner = inner.lock().await;
            if inner.table.is_interested(&key.security, key.sub_type) {
                return;
            }
        }
        match client
            .unsubscribe(vec![key.security.clone()], vec![key.sub_type])
            .await
        {
            Ok(()) => {
                let mut inner = inner.lock().await;
                inner.pending_unsubscribes.remove(&key);
                inner.subscribed_at.remove(&key);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                tracing::warn!(error = %err, ?key, "OpenD unsubscribe failed");
            }
        }
    })
}
