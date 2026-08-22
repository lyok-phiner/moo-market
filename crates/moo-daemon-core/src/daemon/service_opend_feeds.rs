use std::{sync::Arc, time::Duration};

use tokio::time::Instant;

use moo::{
    api::{KlinePeriod, Security, SubType},
    MooError,
};
use moo_subscription_runtime::{SubscriberId, SubscriptionKey};

use super::{
    service_core::{SubscriptionLifecycleKey, SubscriptionReadiness, SubscriptionRecord},
    service_drainers, DaemonService,
};

impl DaemonService {
    async fn ensure_subscription_ready(&self, security: &Security, sub_type: SubType) -> bool {
        let generation = self.client.connection_generation().await.unwrap_or(0);
        let key = SubscriptionLifecycleKey {
            security: security.clone(),
            sub_type,
            generation,
        };
        let (mut readiness, start_attempt) = {
            let mut inner = self.inner.lock().await;
            if let Some(record) = inner.subscription_records.get(&key) {
                let active = record.state == SubscriptionReadiness::Active;
                let in_flight = record.in_flight;
                let readiness = record.readiness.subscribe();
                if active {
                    inner.stats.subscription_noops += 1;
                    return true;
                }
                if in_flight {
                    inner.stats.subscription_coalesced += 1;
                }
                (readiness, !in_flight)
            } else {
                let (sender, readiness) =
                    tokio::sync::watch::channel(SubscriptionReadiness::Requested);
                inner.subscription_records.insert(
                    key.clone(),
                    SubscriptionRecord {
                        state: SubscriptionReadiness::Requested,
                        in_flight: true,
                        readiness: sender,
                    },
                );
                (readiness, true)
            }
        };
        if !start_attempt {
            loop {
                if *readiness.borrow() == SubscriptionReadiness::Active {
                    return true;
                }
                if *readiness.borrow() == SubscriptionReadiness::Failed
                    || readiness.changed().await.is_err()
                {
                    return false;
                }
            }
        }

        let result = self
            .client
            .subscribe(vec![security.clone()], vec![sub_type])
            .await;
        let success = result.is_ok();
        let sender = {
            let mut inner = self.inner.lock().await;
            if let Some(record) = inner.subscription_records.get_mut(&key) {
                record.in_flight = false;
                record.state = if success {
                    SubscriptionReadiness::Active
                } else {
                    SubscriptionReadiness::Failed
                };
                let sender = record.readiness.clone();
                let state = record.state;
                let _ = sender.send(state);
                Some(sender)
            } else {
                None
            }
        };
        drop(sender);
        if success {
            self.inner.lock().await.stats.opend_subscribe_requests += 1;
        }
        if let Err(err) = result {
            tracing::warn!(?security, ?sub_type, error = %err, "OpenD subscription failed");
        }
        success
    }

    pub(super) async fn ensure_order_book_opend_subscription(&self, security: &Security) {
        if self
            .ensure_subscription_ready(security, SubType::OrderBook)
            .await
        {
            let mut inner = self.inner.lock().await;
            inner.order_book_opend_subscribed.insert(security.clone());
            inner.order_book_subscribe_failed.remove(security);
        } else {
            self.inner
                .lock()
                .await
                .order_book_subscribe_failed
                .insert(security.clone());
        }
    }

    pub(super) async fn ensure_basic_quote_opend_subscription(&self, security: &Security) {
        if self
            .ensure_subscription_ready(security, SubType::Basic)
            .await
        {
            let mut inner = self.inner.lock().await;
            inner.basic_quote_opend_subscribed.insert(security.clone());
            inner.basic_quote_subscribe_failed.remove(security);
        } else {
            self.inner
                .lock()
                .await
                .basic_quote_subscribe_failed
                .insert(security.clone());
        }
    }

    pub(super) async fn refresh_basic_quote_cache_if_missing(&self, security: &Security) {
        {
            let mut inner = self.inner.lock().await;
            if inner.snapshots.get(security).is_some() {
                inner.basic_quote_refresh_failed.remove(security);
                return;
            }
            inner.basic_quote_refresh_attempted.insert(security.clone());
            inner.stats.opend_get_basic_quote_requests += 1;
        }

        match self.client.get_basic_quote(vec![security.clone()]).await {
            Ok(results) => {
                let mut inner = self.inner.lock().await;
                for result in results {
                    if let Some(quote) = result.quote {
                        inner.basic_quote_refresh_failed.remove(&quote.security);
                        inner.snapshots.update(quote);
                    }
                }
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .basic_quote_refresh_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "BasicQuote cache refresh failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub(super) async fn refresh_order_book_cache_if_missing(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.order_books.contains_key(security) {
                return;
            }
        }

        match self.client.get_order_book(vec![security.clone()]).await {
            Ok(results) => {
                let mut inner = self.inner.lock().await;
                for result in results {
                    if let Some(snapshot) = result.snapshot {
                        inner.order_books.insert(snapshot.symbol.clone(), snapshot);
                    }
                }
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    error = %err,
                    "OrderBook cache refresh failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub(super) async fn refresh_ticker_cache_if_missing(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.ticker_cache.contains_key(security) {
                return;
            }
        }

        match self.client.get_ticker(security.clone(), 100).await {
            Ok(result) => {
                let mut inner = self.inner.lock().await;
                inner.ticker_cache.insert(result.security.clone(), result);
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    error = %err,
                    "Ticker cache refresh failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub(super) async fn ensure_ticker_opend_subscription(&self, security: &Security) {
        if self
            .ensure_subscription_ready(security, SubType::Ticker)
            .await
        {
            let mut inner = self.inner.lock().await;
            inner.ticker_opend_subscribed.insert(security.clone());
            inner.ticker_subscribe_failed.remove(security);
        } else {
            self.inner
                .lock()
                .await
                .ticker_subscribe_failed
                .insert(security.clone());
        }
    }

    pub(super) async fn ensure_kline_opend_subscription(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) {
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            tracing::info!(target = "candle.runtime", stage = "k1m_resource_request", symbol = %moo::api::helpers::format_symbol(security), period = ?period, "candle.runtime.resource_request");
        }
        let key = (security.clone(), period);
        if self
            .ensure_subscription_ready(security, SubType::Kline(period))
            .await
        {
            let mut inner = self.inner.lock().await;
            inner.kline_opend_subscribed.insert(key.clone());
            inner.kline_subscribe_failed.remove(&key);
            if std::env::var("MOO_TRACE_CANDLES")
                .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            {
                tracing::info!(
                    target = "candle.runtime",
                    stage = "CANDLE_BOOTSTRAP",
                    symbol = %moo::api::helpers::format_symbol(security),
                    period = ?period,
                    step = "sub_ack",
                    "CANDLE_BOOTSTRAP"
                );
            }
        } else {
            self.inner.lock().await.kline_subscribe_failed.insert(key);
        }
    }

    pub(super) async fn ensure_timeline_opend_subscription(&self, security: &Security) {
        if self
            .ensure_subscription_ready(security, SubType::Timeline)
            .await
        {
            let mut inner = self.inner.lock().await;
            inner.timeline_opend_subscribed.insert(security.clone());
            inner.timeline_subscribe_failed.remove(security);
        } else {
            self.inner
                .lock()
                .await
                .timeline_subscribe_failed
                .insert(security.clone());
        }
    }

    pub(super) async fn remove_interest(
        &self,
        subscriber_id: SubscriberId,
        security: &Security,
        sub_type: SubType,
    ) -> Result<bool, MooError> {
        let mut inner = self.inner.lock().await;
        Ok(inner
            .table
            .remove_interest(subscriber_id, security, sub_type))
    }

    pub(super) async fn schedule_or_run_unsubscribe(&self, key: SubscriptionKey) {
        let elapsed = {
            let inner = self.inner.lock().await;
            inner
                .subscribed_at
                .get(&key)
                .map(Instant::elapsed)
                .unwrap_or(self.min_subscription_duration)
        };
        let delay = self.min_subscription_duration.saturating_sub(elapsed);
        if delay.is_zero() {
            service_drainers::spawn_delayed_unsubscribe(
                Arc::clone(&self.client),
                Arc::clone(&self.inner),
                key,
                Duration::ZERO,
            )
            .await;
        } else {
            let handle = service_drainers::spawn_delayed_unsubscribe(
                Arc::clone(&self.client),
                Arc::clone(&self.inner),
                key.clone(),
                delay,
            )
            .await;
            self.inner
                .lock()
                .await
                .pending_unsubscribes
                .insert(key, handle);
        }
    }
}
