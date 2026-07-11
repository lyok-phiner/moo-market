use std::{sync::Arc, time::Duration};

use tokio::time::Instant;

use crate::{
    api::{KlinePeriod, Security, SubType},
    daemon::subscription_table::{SubscriberId, SubscriptionKey},
    MooError,
};

use super::{service_drainers, DaemonService};

impl DaemonService {
    pub(super) async fn ensure_order_book_opend_subscription(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.order_book_opend_subscribed.contains(security) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::OrderBook])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.order_book_opend_subscribed.insert(security.clone());
                inner.order_book_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .order_book_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "OrderBook OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub(super) async fn ensure_basic_quote_opend_subscription(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.basic_quote_opend_subscribed.contains(security) {
                tracing::debug!(
                    symbol = %crate::api::helpers::format_symbol(security),
                    "BasicQuote OpenD subscription already effective"
                );
                return;
            }
        }
        tracing::debug!(
            symbol = %crate::api::helpers::format_symbol(security),
            "BasicQuote OpenD subscribe requested"
        );
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Basic])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.basic_quote_opend_subscribed.insert(security.clone());
                inner.basic_quote_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
                tracing::debug!(
                    symbol = %crate::api::helpers::format_symbol(security),
                    "BasicQuote OpenD subscribe accepted"
                );
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .basic_quote_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "BasicQuote OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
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
        {
            let inner = self.inner.lock().await;
            if inner.ticker_opend_subscribed.contains(security) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Ticker])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.ticker_opend_subscribed.insert(security.clone());
                inner.ticker_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .ticker_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "Ticker OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub(super) async fn ensure_kline_opend_subscription(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) {
        let key = (security.clone(), period);
        {
            let inner = self.inner.lock().await;
            if inner.kline_opend_subscribed.contains(&key) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Kline(period)])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.kline_opend_subscribed.insert(key.clone());
                inner.kline_subscribe_failed.remove(&key);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner.lock().await.kline_subscribe_failed.insert(key);
                tracing::warn!(
                    ?security,
                    ?period,
                    error = %err,
                    "Kline OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub(super) async fn ensure_timeline_opend_subscription(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.timeline_opend_subscribed.contains(security) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Timeline])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.timeline_opend_subscribed.insert(security.clone());
                inner.timeline_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .timeline_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "Timeline OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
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
