use std::sync::Arc;

use tokio::{
    sync::Mutex,
    task::JoinHandle,
    time::{Duration, Instant},
};

use crate::{
    api::{KlinePeriod, Security, SubType},
    daemon::{subscription_table::SubscriptionKey, DaemonQuoteClient},
    MarketDataFeed,
};

use super::{DaemonService, Inner};

impl DaemonService {
    pub async fn drain_due_basic_quote_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .basic_quote_pending_unsubscribes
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
                inner.basic_quote_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_basic_quote_unsubscribe_if_still_due(security)
                .await;
        }
    }

    async fn run_basic_quote_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::BasicQuote)
                || !inner.basic_quote_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Basic])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.basic_quote_opend_subscribed.remove(&security);
                inner.basic_quote_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.basic_quote_unsub_delay;
                inner
                    .basic_quote_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner
                    .basic_quote_unsubscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.basic_quote_unsub_delay.as_millis(),
                    "BasicQuote delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn drain_due_order_book_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .order_book_pending_unsubscribes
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
                inner.order_book_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_order_book_unsubscribe_if_still_due(security).await;
        }
    }

    async fn run_order_book_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::OrderBook)
                || !inner.order_book_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::OrderBook])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.order_book_opend_subscribed.remove(&security);
                inner.order_book_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.order_book_unsub_delay;
                inner
                    .order_book_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner.order_book_unsubscribe_failed.insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.order_book_unsub_delay.as_millis(),
                    "OrderBook delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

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

    pub async fn basic_quote_pending_unsubscribe_count(&self) -> usize {
        self.inner
            .lock()
            .await
            .basic_quote_pending_unsubscribes
            .len()
    }

    pub async fn basic_quote_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .basic_quote_opend_subscribed
            .contains(security)
    }

    pub async fn basic_quote_pending_unsubscribe_due_in(
        &self,
        security: &Security,
    ) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .basic_quote_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
    }

    pub async fn order_book_pending_unsubscribe_count(&self) -> usize {
        self.inner
            .lock()
            .await
            .order_book_pending_unsubscribes
            .len()
    }

    pub async fn order_book_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .order_book_opend_subscribed
            .contains(security)
    }

    pub async fn order_book_pending_unsubscribe_due_in(
        &self,
        security: &Security,
    ) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .order_book_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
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
