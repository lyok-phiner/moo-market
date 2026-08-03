use tokio::{sync::mpsc, time::Instant};

use crate::daemon::{DaemonEvent, FeedOwnership, SubscriptionLease};
use moo::{
    api::{BasicQuote, MarketDataFeed, Security, SubType, SymbolView},
    MooError,
};
use moo_subscription_runtime::{FeedLeaseOwner, SubscriberId, SubscriptionKey};

use moo_daemon_models::IpcEvent;

use super::DaemonService;

impl DaemonService {
    pub async fn subscribe_basic(&self, security: Security) -> Result<SubscriptionLease, MooError> {
        self.subscribe(vec![(security, SubType::Basic)]).await
    }

    pub async fn subscribe(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> Result<SubscriptionLease, MooError> {
        let (tx, rx) = mpsc::channel(256);
        let subscriber_id = {
            let mut inner = self.inner.lock().await;
            inner.next_subscriber_id += 1;
            let subscriber_id = SubscriberId(inner.next_subscriber_id);
            inner.subscriber_senders.insert(subscriber_id, tx);
            subscriber_id
        };
        let snapshots = self
            .add_interest_pairs_for_subscriber(subscriber_id, interests)
            .await?;

        Ok(SubscriptionLease {
            subscriber_id,
            receiver: rx,
            initial_snapshot: snapshots.into_iter().next(),
        })
    }

    pub async fn add_interests_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Result<Vec<BasicQuote>, MooError> {
        let interests = securities
            .into_iter()
            .flat_map(|security| {
                sub_types
                    .iter()
                    .copied()
                    .map(move |sub_type| (security.clone(), sub_type))
            })
            .collect();
        self.add_interest_pairs_for_subscriber(subscriber_id, interests)
            .await
    }

    pub async fn add_interest_pairs_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        interests: Vec<(Security, SubType)>,
    ) -> Result<Vec<BasicQuote>, MooError> {
        let mut real_subs = Vec::new();
        let mut snapshots = Vec::new();
        {
            let mut inner = self.inner.lock().await;
            for (security, sub_type) in &interests {
                let key = SubscriptionKey::new(security.clone(), *sub_type);
                if let Some(handle) = inner.pending_unsubscribes.remove(&key) {
                    handle.abort();
                }
                let needs_real_sub =
                    inner
                        .table
                        .add_interest(subscriber_id, security.clone(), *sub_type)
                        && !inner.restored_subscriptions.contains(&key);
                if needs_real_sub {
                    real_subs.push((security.clone(), *sub_type));
                }
                if let Some(snapshot) = inner.snapshots.get(security).cloned() {
                    snapshots.push(snapshot);
                }
            }
        }

        for (security, sub_type) in &real_subs {
            self.client
                .subscribe(vec![security.clone()], vec![*sub_type])
                .await?;
            let mut inner = self.inner.lock().await;
            inner.subscribed_at.insert(
                SubscriptionKey::new(security.clone(), *sub_type),
                Instant::now(),
            );
            inner.stats.opend_subscribe_requests += 1;
            inner
                .feed_owners
                .entry(security.clone())
                .or_insert_with(std::collections::HashSet::new)
                .insert(FeedOwnership::Manual);
        }

        self.persist_current_subscriptions().await?;
        Ok(snapshots)
    }

    /// Subscribe to daemon-originated IPC events.
    /// Returns a receiver that can be used by an IPC session.
    pub async fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<IpcEvent> {
        self.inner.lock().await.event_broadcast.subscribe()
    }

    /// Broadcast an event to all connected IPC session event subscribers.
    pub async fn broadcast_event(&self, event: IpcEvent) {
        let mut inner = self.inner.lock().await;
        inner.stats.ipc_events_published += 1;
        let _ = inner.event_broadcast.send(event);
    }

    /// Compatibility helper for tests.
    ///
    /// Uses a synthetic `FeedLeaseOwner::session(SubscriberId(0))` as a placeholder
    /// for single-owner test scenarios. Do not use in production IPC paths.
    #[doc(hidden)]
    pub async fn ensure_symbol_feeds(
        &self,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        self.ensure_symbol_feeds_for(FeedLeaseOwner::session(SubscriberId(0)), security, feeds)
            .await
    }

    /// Compatibility helper for tests.
    ///
    /// Uses a synthetic `FeedLeaseOwner::session(SubscriberId(0))` as a placeholder
    /// for single-owner test scenarios. Do not use in production IPC paths.
    #[doc(hidden)]
    pub async fn release_symbol_feeds(
        &self,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        self.release_symbol_feeds_for(FeedLeaseOwner::session(SubscriberId(0)), security, feeds)
            .await
    }

    pub async fn restore_current_subscriptions_after_reconnect(&self) -> Result<usize, MooError> {
        let generation = self.client.connection_generation().await.unwrap_or(0);
        let keys = {
            let mut inner = self.inner.lock().await;
            inner
                .subscription_records
                .retain(|key, _| key.generation == generation);
            super::service_status::union_subscription_keys(&inner)
                .into_iter()
                .collect::<Vec<_>>()
        };
        for key in &keys {
            self.client
                .subscribe(vec![key.security.clone()], vec![key.sub_type])
                .await?;
        }
        tracing::info!(
            subscription_count = keys.len(),
            "OpenD subscription restore completed"
        );
        Ok(keys.len())
    }

    pub async fn restore_global_subscriptions(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> Result<(), MooError> {
        let mut real_subs = Vec::new();
        {
            let mut inner = self.inner.lock().await;
            for (security, sub_type) in &interests {
                let key = SubscriptionKey::new(security.clone(), *sub_type);
                if let Some(handle) = inner.pending_unsubscribes.remove(&key) {
                    handle.abort();
                }
                if !inner.table.is_interested(security, *sub_type)
                    && inner.restored_subscriptions.insert(key.clone())
                {
                    inner.subscribed_at.insert(key, Instant::now());
                    real_subs.push((security.clone(), *sub_type));
                }
            }
        }
        for (security, sub_type) in real_subs {
            self.client
                .subscribe(vec![security], vec![sub_type])
                .await?;
            self.inner.lock().await.stats.opend_subscribe_requests += 1;
            // Label as persisted intent when called from startup restore path
            // (called during startup feed acquisition with StartupAuto,
            //  during runtime refresh with RuntimeRefreshAuto,
            //  and during initial persisted subscription restore with PersistedIntent)
        }
        Ok(())
    }

    pub async fn unsubscribe(
        &self,
        subscriber_id: SubscriberId,
        security: &Security,
        sub_type: SubType,
    ) -> Result<(), MooError> {
        let key = SubscriptionKey::new(security.clone(), sub_type);
        let restored = self
            .inner
            .lock()
            .await
            .restored_subscriptions
            .contains(&key);
        let became_empty = self
            .remove_interest(subscriber_id, security, sub_type)
            .await?;
        if became_empty && !restored {
            self.schedule_or_run_unsubscribe(key).await;
        }
        self.persist_current_subscriptions().await
    }

    pub async fn remove_subscriber(&self, subscriber_id: SubscriberId) -> Result<(), MooError> {
        // Clean up feed leases owned by this subscriber
        {
            let mut inner = self.inner.lock().await;
            let released = inner
                .feed_leases
                .release_all_for_owner(FeedLeaseOwner::session(subscriber_id));
            for (security, feed) in released {
                if feed == MarketDataFeed::BasicQuote {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::BasicQuote)
                    {
                        inner.basic_quote_partial_released.insert(security.clone());
                    } else {
                        inner.basic_quote_partial_released.remove(&security);
                        inner.basic_quote_final_released.insert(security.clone());
                        if inner.basic_quote_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.basic_quote_unsub_delay;
                            inner
                                .basic_quote_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.basic_quote_unsub_delay.as_millis(),
                                "scheduled BasicQuote delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if feed == MarketDataFeed::OrderBook {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::OrderBook)
                    {
                        inner.order_book_partial_released.insert(security.clone());
                    } else {
                        inner.order_book_partial_released.remove(&security);
                        inner.order_book_final_released.insert(security.clone());
                        if inner.order_book_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.order_book_unsub_delay;
                            inner
                                .order_book_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.order_book_unsub_delay.as_millis(),
                                "scheduled OrderBook delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if feed == MarketDataFeed::Ticker {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Ticker)
                    {
                        inner.ticker_partial_released.insert(security.clone());
                    } else {
                        inner.ticker_partial_released.remove(&security);
                        inner.ticker_final_released.insert(security.clone());
                        if inner.ticker_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.ticker_unsub_delay;
                            inner
                                .ticker_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.ticker_unsub_delay.as_millis(),
                                "scheduled Ticker delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if feed == MarketDataFeed::Timeline {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Timeline)
                    {
                        // other owners remain
                    } else {
                        inner.timeline_pending_unsubscribes.remove(&security);
                        if inner.timeline_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.timeline_unsub_delay;
                            inner
                                .timeline_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.timeline_unsub_delay.as_millis(),
                                "scheduled Timeline delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if let MarketDataFeed::Kline { period } = feed {
                    let key = (security.clone(), period);
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Kline { period })
                    {
                        // other owners remain
                    } else {
                        inner.kline_pending_unsubscribes.remove(&key);
                        if inner.kline_opend_subscribed.contains(&key) {
                            let due_at = Instant::now() + self.kline_unsub_delay;
                            inner.kline_pending_unsubscribes.insert(key, due_at);
                            tracing::debug!(
                                ?security,
                                ?period,
                                delay_ms = self.kline_unsub_delay.as_millis(),
                                "scheduled Kline delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
            }
        }
        let emptied = {
            let mut inner = self.inner.lock().await;
            inner.subscriber_senders.remove(&subscriber_id);
            inner.table.remove_all_for_subscriber(subscriber_id)
        };
        for key in emptied {
            if !self
                .inner
                .lock()
                .await
                .restored_subscriptions
                .contains(&key)
            {
                self.schedule_or_run_unsubscribe(key).await;
            }
        }
        self.persist_current_subscriptions().await
    }
}

// ===================== 000S.22 SubscriptionControlCapability ================
// Thin daemon-core adapter: delegates to the existing daemon methods (which own
// the orchestration), maps errors, and adapts the daemon lease channel
// (Receiver<DaemonEvent>) to the runtime lease channel (Receiver<BasicQuote>).
// DaemonEvent::Ipc is never constructed anywhere in the workspace; the relay
// therefore forwards only BasicQuote, preserving the pre-migration behavior
// where the session drained and dropped those events.

use moo_subscription_runtime::SubscriptionLease as RuntimeSubscriptionLease;
use moo_subscription_runtime::{SubscriptionControlCapability, SubscriptionControlError};

fn sc_err(err: MooError) -> SubscriptionControlError {
    SubscriptionControlError(err.to_string())
}

impl SubscriptionControlCapability for DaemonService {
    fn subscribe(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<RuntimeSubscriptionLease, SubscriptionControlError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            let daemon_lease = DaemonService::subscribe(self, interests)
                .await
                .map_err(sc_err)?;
            let (tx, rx) = mpsc::channel(256);
            let mut daemon_rx = daemon_lease.receiver;
            tokio::spawn(async move {
                while let Some(event) = daemon_rx.recv().await {
                    if let DaemonEvent::BasicQuote(quote) = event {
                        let _ = tx.send(quote).await;
                    }
                }
            });
            Ok(RuntimeSubscriptionLease {
                subscriber_id: daemon_lease.subscriber_id,
                receiver: rx,
                initial_snapshot: daemon_lease.initial_snapshot,
            })
        })
    }

    fn subscribe_events(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = tokio::sync::broadcast::Receiver<IpcEvent>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { DaemonService::subscribe_events(self).await })
    }

    fn remove_subscriber(
        &self,
        subscriber_id: SubscriberId,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), SubscriptionControlError>> + Send + '_>,
    > {
        Box::pin(async move {
            DaemonService::remove_subscriber(self, subscriber_id)
                .await
                .map_err(sc_err)
        })
    }

    fn ensure_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<SymbolView, SubscriptionControlError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            DaemonService::ensure_symbol_feeds_for(self, owner, symbol, feeds)
                .await
                .map_err(sc_err)
        })
    }

    fn release_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<SymbolView, SubscriptionControlError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            DaemonService::release_symbol_feeds_for(self, owner, symbol, feeds)
                .await
                .map_err(sc_err)
        })
    }

    fn add_interests_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<BasicQuote>, SubscriptionControlError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            DaemonService::add_interests_for_subscriber(self, subscriber_id, securities, sub_types)
                .await
                .map_err(sc_err)
        })
    }

    fn unsubscribe(
        &self,
        subscriber_id: SubscriberId,
        security: Security,
        sub_type: SubType,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), SubscriptionControlError>> + Send + '_>,
    > {
        Box::pin(async move {
            DaemonService::unsubscribe(self, subscriber_id, &security, sub_type)
                .await
                .map_err(sc_err)
        })
    }
}
