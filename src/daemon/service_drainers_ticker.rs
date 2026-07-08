use tokio::time::{Duration, Instant};

use crate::{
    api::{Security, SubType},
    MarketDataFeed,
};

use super::DaemonService;

impl DaemonService {
    pub async fn drain_due_ticker_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .ticker_pending_unsubscribes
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
                inner.ticker_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_ticker_unsubscribe_if_still_due(security).await;
        }
    }

    async fn run_ticker_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::Ticker)
                || !inner.ticker_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Ticker])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.ticker_opend_subscribed.remove(&security);
                inner.ticker_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.ticker_unsub_delay;
                inner
                    .ticker_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner.ticker_unsubscribe_failed.insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.ticker_unsub_delay.as_millis(),
                    "Ticker delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn ticker_pending_unsubscribe_count(&self) -> usize {
        self.inner.lock().await.ticker_pending_unsubscribes.len()
    }

    pub async fn ticker_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .ticker_opend_subscribed
            .contains(security)
    }

    pub async fn ticker_pending_unsubscribe_due_in(&self, security: &Security) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .ticker_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
    }
}
