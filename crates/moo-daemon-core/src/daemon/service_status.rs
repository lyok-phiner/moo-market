use std::collections::HashSet;

use crate::daemon::{DaemonStats, PersistedSubscription, SubscriberId};
use moo::api::{Security, SubType};

use crate::daemon::{
    BasicQuotePolicyStats, KlinePolicyStats, OrderBookPolicyStats, SubscriptionKey,
    TickerPolicyStats, TimelinePolicyStats,
};
use moo::api::MarketDataFeed;

use super::Inner;

pub(super) fn union_subscription_keys(inner: &Inner) -> HashSet<SubscriptionKey> {
    let mut keys = inner.table.keys().into_iter().collect::<HashSet<_>>();
    keys.extend(inner.restored_subscriptions.iter().cloned());
    keys
}

pub(super) fn basic_quote_policy_stats_from_inner(inner: &Inner) -> BasicQuotePolicyStats {
    BasicQuotePolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::BasicQuote),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::BasicQuote),
        opend_subscribed_count: inner.basic_quote_opend_subscribed.len(),
        pending_unsubscribe_count: inner.basic_quote_pending_unsubscribes.len(),
        subscribe_failed_count: inner.basic_quote_subscribe_failed.len(),
        unsubscribe_failed_count: inner.basic_quote_unsubscribe_failed.len(),
    }
}

pub(super) fn order_book_policy_stats_from_inner(inner: &Inner) -> OrderBookPolicyStats {
    OrderBookPolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::OrderBook),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::OrderBook),
        backend_subscribed_count: inner.order_book_opend_subscribed.len(),
        pending_unsubscribe_count: inner.order_book_pending_unsubscribes.len(),
        subscribe_failed_count: inner.order_book_subscribe_failed.len(),
        unsubscribe_failed_count: inner.order_book_unsubscribe_failed.len(),
    }
}

pub(super) fn ticker_policy_stats_from_inner(inner: &Inner) -> TickerPolicyStats {
    TickerPolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::Ticker),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::Ticker),
        backend_subscribed_count: inner.ticker_opend_subscribed.len(),
        pending_unsubscribe_count: inner.ticker_pending_unsubscribes.len(),
        subscribe_failed_count: inner.ticker_subscribe_failed.len(),
        unsubscribe_failed_count: inner.ticker_unsubscribe_failed.len(),
    }
}

pub(super) fn kline_policy_stats_from_inner(inner: &Inner) -> KlinePolicyStats {
    KlinePolicyStats {
        active_lease_count: inner.feed_leases.kline_lease_count(),
        active_symbol_count: inner.feed_leases.kline_active_symbols().len(),
        active_symbol_period_count: inner.kline_opend_subscribed.len(),
        backend_subscribed_count: inner.kline_opend_subscribed.len(),
        pending_unsubscribe_count: inner.kline_pending_unsubscribes.len(),
        subscribe_failed_count: inner.kline_subscribe_failed.len(),
        unsubscribe_failed_count: inner.kline_unsubscribe_failed.len(),
    }
}

pub(super) fn timeline_policy_stats_from_inner(inner: &Inner) -> TimelinePolicyStats {
    TimelinePolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::Timeline),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::Timeline),
        backend_subscribed_count: inner.timeline_opend_subscribed.len(),
        pending_unsubscribe_count: inner.timeline_pending_unsubscribes.len(),
        subscribe_failed_count: inner.timeline_subscribe_failed.len(),
        unsubscribe_failed_count: inner.timeline_unsubscribe_failed.len(),
    }
}

impl super::DaemonService {
    pub async fn basic_quote_policy_stats(&self) -> BasicQuotePolicyStats {
        let inner = self.inner.lock().await;
        basic_quote_policy_stats_from_inner(&inner)
    }

    pub async fn order_book_policy_stats(&self) -> OrderBookPolicyStats {
        let inner = self.inner.lock().await;
        order_book_policy_stats_from_inner(&inner)
    }

    pub async fn ticker_policy_stats(&self) -> TickerPolicyStats {
        let inner = self.inner.lock().await;
        ticker_policy_stats_from_inner(&inner)
    }

    pub async fn kline_policy_stats(&self) -> KlinePolicyStats {
        let inner = self.inner.lock().await;
        kline_policy_stats_from_inner(&inner)
    }

    pub async fn timeline_policy_stats(&self) -> TimelinePolicyStats {
        let inner = self.inner.lock().await;
        timeline_policy_stats_from_inner(&inner)
    }
}

impl super::DaemonService {
    pub async fn subscribers_for(
        &self,
        security: &Security,
        sub_type: SubType,
    ) -> Vec<SubscriberId> {
        self.inner
            .lock()
            .await
            .table
            .subscribers_for(security, sub_type)
    }

    pub(crate) async fn record_ipc_request(&self) {
        self.inner.lock().await.stats.ipc_requests_total += 1;
    }

    pub async fn record_warm_bootstrap_attempt(&self) {
        self.inner.lock().await.stats.warm_bootstrap_attempts += 1;
    }

    pub async fn record_warm_bootstrap_fallback(&self) {
        self.inner.lock().await.stats.warm_bootstrap_fallbacks += 1;
    }

    pub async fn record_warm_bootstrap_success(
        &self,
        products: usize,
        bytes: usize,
        latency_us: u64,
    ) {
        let mut inner = self.inner.lock().await;
        inner.stats.warm_bootstrap_successes += 1;
        inner.stats.warm_bootstrap_products_received += products as u64;
        inner.stats.warm_bootstrap_payload_bytes += bytes as u64;
        inner.stats.warm_bootstrap_latency_us += latency_us;
        inner.stats.warm_bootstrap_legacy_requests_avoided += products as u64;
        inner.stats.warm_bootstrap_opend_requests_avoided += products as u64;
    }

    pub async fn stats(&self) -> DaemonStats {
        self.inner.lock().await.stats.clone()
    }

    pub async fn pending_unsubscribe_count(&self) -> usize {
        self.inner.lock().await.pending_unsubscribes.len()
    }

    pub async fn persisted_entries(&self) -> Vec<PersistedSubscription> {
        let inner = self.inner.lock().await;
        union_subscription_keys(&inner)
            .into_iter()
            .map(|key| PersistedSubscription {
                security: key.security,
                sub_type: key.sub_type,
            })
            .collect()
    }

    pub async fn subscriber_count(&self) -> usize {
        self.inner.lock().await.subscriber_senders.len()
    }

    pub async fn subscription_count(&self) -> usize {
        let inner = self.inner.lock().await;
        union_subscription_keys(&inner).len()
    }

    pub async fn set_opend_status(&self, status: crate::daemon::OpenDConnectionStatus) {
        let previous_generation = self.opend_status.lock().await.generation;
        let generation_changed = status.generation != previous_generation;
        *self.opend_status.lock().await = status.clone();
        if generation_changed {
            self.handle_timeline_generation_change(status.generation)
                .await;
        }
    }

    async fn handle_timeline_generation_change(&self, generation: u64) {
        let mut inner = self.inner.lock().await;
        inner.timeline_generation = generation;
        let symbols = inner
            .timeline_repository
            .iter()
            .map(|(key, _)| key.symbol.clone())
            .collect::<Vec<_>>();
        for symbol in symbols {
            let keys = inner
                .timeline_repository
                .keys()
                .filter(|key| key.symbol == symbol)
                .cloned()
                .collect::<Vec<_>>();
            let mut service = std::mem::take(&mut inner.timeline_service);
            for key in keys {
                service.mark_resyncing(&mut inner.timeline_repository, &key);
            }
            inner.timeline_service = service;
            let _ = inner
                .event_broadcast
                .send(moo::IpcEvent::TimelineResetRequired(
                    moo::TimelineResetRequired {
                        symbol: symbol.clone(),
                        generation,
                        revision: None,
                    },
                ));
            let _ = inner.event_broadcast.send(moo::IpcEvent::TimelineStatus(
                moo::TimelineStatusUpdate {
                    symbol: symbol.clone(),
                    status: moo::TimelineStatus::Resyncing,
                    generation,
                    revision: None,
                },
            ));
            for key in inner
                .timeline_repository
                .keys()
                .filter(|key| key.symbol == symbol)
            {
                let _ = inner
                    .event_broadcast
                    .send(moo::IpcEvent::TimelineResetRequiredByKey(
                        moo::TimelineKeyResetRequired {
                            key: key.clone(),
                            generation,
                            revision: None,
                        },
                    ));
                let _ = inner
                    .event_broadcast
                    .send(moo::IpcEvent::TimelineStatusByKey(
                        moo::TimelineKeyStatusUpdate {
                            key: key.clone(),
                            status: moo::TimelineStatus::Resyncing,
                            generation,
                            revision: None,
                        },
                    ));
            }
        }
    }

    pub async fn opend_status(&self) -> crate::daemon::OpenDConnectionStatus {
        self.opend_status.lock().await.clone()
    }

    pub async fn daemon_hello(&self) -> moo::DaemonHello {
        self.inner.lock().await.diagnostics.hello.clone()
    }

    pub async fn status(&self) -> crate::daemon::DaemonStatus {
        let opend = self.opend_status().await;
        let inner = self.inner.lock().await;
        let rate_limit_status = self.rate_limit_state.lock().await.diagnostic_status();
        crate::daemon::DaemonStatus {
            opend,
            stats: inner.stats.clone(),
            subscriber_count: inner.subscriber_senders.len(),
            subscription_count: union_subscription_keys(&inner).len(),
            pending_unsubscribe_count: inner.pending_unsubscribes.len(),
            basic_quote_policy: basic_quote_policy_stats_from_inner(&inner),
            order_book_policy: order_book_policy_stats_from_inner(&inner),
            ticker_policy: ticker_policy_stats_from_inner(&inner),
            kline_policy: kline_policy_stats_from_inner(&inner),
            timeline_policy: timeline_policy_stats_from_inner(&inner),
            startup_feed: inner.startup_feed_result.clone(),
            diagnostics: inner.diagnostics.clone(),
            last_refresh: inner.last_refresh.clone(),
            rate_limit_status,
            static_metadata_stale: self.static_metadata.is_stale().await,
            static_metadata_persistence: {
                let health = self.static_metadata.persistence_health().await;
                crate::daemon::StaticMetadataPersistenceStatus {
                    healthy: health.healthy,
                    runtime_revision: health.runtime_revision,
                    persisted_revision: health.persisted_revision,
                    last_success_at: health.last_success_at,
                    last_failure_at: health.last_failure_at,
                    failure_kind: health.failure_kind,
                }
            },
        }
    }

    /// P194: broadcast the current daemon status to all subscribed clients so
    /// a live session observes `ReadyButRefreshRequired` / Ready transitions
    /// (and clears a stale indicator) without any OpenD access or polling.
    pub async fn broadcast_status(&self) {
        let status = self.status().await;
        let _ = self
            .inner
            .lock()
            .await
            .event_broadcast
            .send(moo::IpcEvent::StatusChanged(status));
    }
}
