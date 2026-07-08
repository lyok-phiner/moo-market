use tokio::time::{Duration, Instant};

use crate::{
    api::{KlinePeriod, Security, SubType},
    MarketDataFeed,
};

use super::DaemonService;

impl DaemonService {
    pub async fn drain_due_kline_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .kline_pending_unsubscribes
                .iter()
                .filter_map(|(key, due_at)| {
                    if *due_at <= now {
                        Some(key.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for key in &due {
                inner.kline_pending_unsubscribes.remove(key);
            }
            due
        };
        for (security, period) in due {
            self.run_kline_unsubscribe_if_still_due(security, period)
                .await;
        }
    }

    async fn run_kline_unsubscribe_if_still_due(&self, security: Security, period: KlinePeriod) {
        let key = (security.clone(), period);
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::Kline { period })
                || !inner.kline_opend_subscribed.contains(&key)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Kline(period)])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.kline_opend_subscribed.remove(&key);
                inner.kline_unsubscribe_failed.remove(&key);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.kline_unsub_delay;
                inner
                    .kline_pending_unsubscribes
                    .insert(key.clone(), retry_due_at);
                inner.kline_unsubscribe_failed.insert(key);
                tracing::warn!(
                    ?security,
                    ?period,
                    error = %err,
                    retry_delay_ms = self.kline_unsub_delay.as_millis(),
                    "Kline delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn kline_pending_unsubscribe_due_in(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) -> Option<Duration> {
        let key = (security.clone(), period);
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .kline_pending_unsubscribes
            .get(&key)
            .map(|due_at| due_at.saturating_duration_since(now))
    }

    pub async fn kline_is_opend_subscribed(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) -> bool {
        let key = (security.clone(), period);
        self.inner
            .lock()
            .await
            .kline_opend_subscribed
            .contains(&key)
    }
}
