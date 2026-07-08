use tokio::time::{Duration, Instant};

use crate::{
    api::{Security, SubType},
    MarketDataFeed,
};

use super::DaemonService;

impl DaemonService {
    pub async fn drain_due_timeline_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .timeline_pending_unsubscribes
                .iter()
                .filter_map(|(security, due_at)| {
                    if *due_at <= now {
                        Some(security.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for security in &due {
                inner.timeline_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_timeline_unsubscribe_if_still_due(security).await;
        }
    }

    async fn run_timeline_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::Timeline)
                || !inner.timeline_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Timeline])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.timeline_opend_subscribed.remove(&security);
                inner.timeline_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.timeline_unsub_delay;
                inner
                    .timeline_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner.timeline_unsubscribe_failed.insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.timeline_unsub_delay.as_millis(),
                    "Timeline delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn timeline_pending_unsubscribe_count(&self) -> usize {
        self.inner.lock().await.timeline_pending_unsubscribes.len()
    }

    pub async fn timeline_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .timeline_opend_subscribed
            .contains(security)
    }

    pub async fn timeline_pending_unsubscribe_due_in(
        &self,
        security: &Security,
    ) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .timeline_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
    }
}
