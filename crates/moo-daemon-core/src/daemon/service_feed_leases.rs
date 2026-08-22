use tokio::time::Instant;

use crate::daemon::view::{
    basic_quote_requested, order_book_requested, symbol_view, ticker_requested,
};
use moo::{
    api::{KlinePeriod, MarketDataFeed, Security, SymbolView},
    MooError,
};
use moo_subscription_runtime::{BasicQuoteFeedPolicyState, FeedLeaseOwner};

use super::DaemonService;

impl DaemonService {
    pub async fn register_core_symbols(&self, symbols: &[Security]) -> Result<usize, MooError> {
        for security in symbols {
            self.ensure_symbol_feeds_for_impl(
                FeedLeaseOwner::CoreSymbols,
                security.clone(),
                vec![MarketDataFeed::BasicQuote],
                false,
            )
            .await?;
            // Registration is generation-idempotent locally, but the OpenD
            // subscription and initial cache fill must be retried after a
            // failed bootstrap or connection replacement.
            self.ensure_basic_quote_opend_subscription(security).await;
            self.refresh_basic_quote_cache_if_missing(security).await;
        }
        Ok(symbols.len())
    }

    pub async fn symbol_view(&self, security: Security) -> SymbolView {
        let inner = self.inner.lock().await;
        let quote = inner.snapshots.get(&security).cloned();
        let order_book_present = inner.order_books.contains_key(&security);
        let ticker_present = inner.ticker_cache.contains_key(&security);
        let timeline_present = inner.timeline_repository.iter().any(|(key, dataset)| {
            key.symbol == security
                && matches!(
                    dataset.acquisition_state,
                    moo::TimelineAcquisitionState::Ready | moo::TimelineAcquisitionState::Empty
                )
        });
        let requested_security = security.clone();
        // R3M-003: query path publishes the current stored rolling value.
        let rolling_3m_pct =
            crate::daemon::rolling_3m::valid_pct(inner.rolling_3m.current(&security));
        symbol_view(
            security,
            quote,
            order_book_present,
            ticker_present,
            timeline_present,
            rolling_3m_pct,
            |feed| {
                inner
                    .feed_leases
                    .has_active_lease(&requested_security, feed)
            },
        )
    }

    /// Ensure feed leases for a specific owner (called from IPC session).
    /// Validate that a security is within the current product/service scope.
    /// Returns `ServiceNotProvided` for instrument types outside application scope.
    /// The rejection message is product-scope based, not a daemon-level ban.
    pub fn ensure_supported_watch_security(security: &Security) -> Result<(), MooError> {
        if !security.is_supported_market_data() {
            return Err(MooError::ServiceNotProvided(format!(
                "service not provided for this instrument type: {:?} {}",
                security.market, security.code
            )));
        }
        Ok(())
    }

    pub async fn ensure_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        self.ensure_symbol_feeds_for_impl(owner, security, feeds, true)
            .await
    }

    async fn ensure_symbol_feeds_for_impl(
        &self,
        owner: FeedLeaseOwner,
        security: Security,
        feeds: Vec<MarketDataFeed>,
        refresh_cache_if_missing: bool,
    ) -> Result<SymbolView, MooError> {
        Self::ensure_supported_watch_security(&security)?;
        tracing::info!(
            symbol = %moo::api::helpers::format_symbol(&security),
            feeds = ?feeds,
            "TIMELINE_LIFECYCLE stage=TIMELINE_LEASE_REQUESTED"
        );
        let (
            should_prepare_basic_quote,
            should_prepare_order_book,
            should_prepare_ticker,
            should_prepare_kline_periods,
            should_prepare_timeline,
        ) = {
            let mut inner = self.inner.lock().await;
            let mut first_basic_quote_lease = false;
            let mut first_order_book_lease = false;
            let mut first_ticker_lease = false;
            let mut first_timeline_lease = false;
            for feed in &feeds {
                let inserted = inner
                    .feed_leases
                    .ensure(owner, security.clone(), feed.clone());
                if inserted && feed == &MarketDataFeed::BasicQuote {
                    first_basic_quote_lease = inner.feed_leases.owner_count(&security, feed) == 1;
                }
                if inserted && feed == &MarketDataFeed::OrderBook {
                    first_order_book_lease = inner.feed_leases.owner_count(&security, feed) == 1;
                }
                if inserted && feed == &MarketDataFeed::Ticker {
                    first_ticker_lease = inner.feed_leases.owner_count(&security, feed) == 1;
                }
                if inserted && feed == &MarketDataFeed::Timeline {
                    first_timeline_lease = true;
                }
            }
            if basic_quote_requested(&feeds) {
                inner.basic_quote_partial_released.remove(&security);
                inner.basic_quote_final_released.remove(&security);
                if inner
                    .basic_quote_pending_unsubscribes
                    .remove(&security)
                    .is_some()
                {
                    tracing::debug!(
                        ?security,
                        "cancelled pending BasicQuote delayed unsubscribe"
                    );
                }
            }
            if order_book_requested(&feeds) {
                inner.order_book_partial_released.remove(&security);
                inner.order_book_final_released.remove(&security);
                if inner
                    .order_book_pending_unsubscribes
                    .remove(&security)
                    .is_some()
                {
                    tracing::debug!(?security, "cancelled pending OrderBook delayed unsubscribe");
                }
            }
            if ticker_requested(&feeds) {
                inner.ticker_partial_released.remove(&security);
                inner.ticker_final_released.remove(&security);
                if inner
                    .ticker_pending_unsubscribes
                    .remove(&security)
                    .is_some()
                {
                    tracing::debug!(?security, "cancelled pending Ticker delayed unsubscribe");
                }
            }
            if feeds.iter().any(|f| f == &MarketDataFeed::Timeline) {
                inner.timeline_pending_unsubscribes.remove(&security);
            }
            let should_prepare_kline_periods: Vec<KlinePeriod> = feeds
                .iter()
                .filter_map(|feed| match feed {
                    MarketDataFeed::Kline { period } => {
                        inner
                            .kline_pending_unsubscribes
                            .remove(&(security.clone(), *period));
                        let is_first = inner.feed_leases.owner_count(&security, feed) == 1;
                        if is_first {
                            Some(*period)
                        } else {
                            None
                        }
                    }
                    _ => None,
                })
                .collect();
            tracing::info!(
                symbol = %moo::api::helpers::format_symbol(&security),
                existing_lease = !first_timeline_lease,
                first_timeline_lease,
                "TIMELINE_LIFECYCLE stage=TIMELINE_LEASE_ACQUIRED"
            );
            (
                basic_quote_requested(&feeds) && first_basic_quote_lease,
                order_book_requested(&feeds) && first_order_book_lease,
                ticker_requested(&feeds) && first_ticker_lease,
                should_prepare_kline_periods,
                feeds.iter().any(|f| f == &MarketDataFeed::Timeline) && first_timeline_lease,
            )
        };
        if should_prepare_basic_quote {
            self.ensure_basic_quote_opend_subscription(&security).await;
        }
        if should_prepare_timeline {
            self.ensure_timeline_opend_subscription(&security).await;
        }
        if refresh_cache_if_missing && basic_quote_requested(&feeds) {
            self.refresh_basic_quote_cache_if_missing(&security).await;
        }
        if order_book_requested(&feeds) {
            self.refresh_order_book_cache_if_missing(&security).await;
        }
        if should_prepare_order_book {
            self.ensure_order_book_opend_subscription(&security).await;
        }
        if ticker_requested(&feeds) {
            self.refresh_ticker_cache_if_missing(&security).await;
        }
        if should_prepare_ticker {
            self.ensure_ticker_opend_subscription(&security).await;
        }
        // P218: establish K_3M subscription readiness BEFORE the candle bootstrap
        // (which runs the realtime GetKL tail). GetKL requires subscription first;
        // running it before the subscription is acked silently fell back to a
        // historical-only snapshot, leaving the forming bar absent.
        for period in should_prepare_kline_periods {
            self.ensure_kline_opend_subscription(&security, period)
                .await;
        }
        // Refresh candles cache for each requested Kline period (history + realtime
        // GetKL tail) only after the K_3M subscription is ready.
        for feed in &feeds {
            if let MarketDataFeed::Kline { period } = feed {
                self.refresh_candles_cache_if_missing(&security, *period)
                    .await;
            }
        }
        // Refresh timeline cache only after the first Timeline subscription has
        // been acknowledged by OpenD.
        if feeds.iter().any(|f| f == &MarketDataFeed::Timeline) {
            let installed = if !refresh_cache_if_missing || {
                let inner = self.inner.lock().await;
                inner.timeline_opend_subscribed.contains(&security)
            } {
                self.refresh_timeline_cache_if_missing(&security).await
            } else {
                false
            };
            // BUGFIX-B04 late-join delivery: when the baseline was already
            // cached (warm daemon, TUI restart, reconnect) or the refresh was
            // skipped, re-broadcast the current snapshot so the joining lease
            // holder sees the intraday chart immediately instead of waiting
            // for the next live push.
            if !installed {
                self.publish_cached_timeline_snapshot(&security).await;
            }
            tracing::info!(
                target: "tui_attach_trace",
                symbol = %moo::api::helpers::format_symbol(&security),
                installed,
                snapshot_replay = !installed,
                "DAEMON_CACHED_SNAPSHOT_REPLAYED"
            );
            tracing::info!(
                symbol = %moo::api::helpers::format_symbol(&security),
                installed,
                "TIMELINE_LIFECYCLE stage=TIMELINE_CACHE_CHECK"
            );
        }
        Ok(self.symbol_view(security).await)
    }

    pub async fn basic_quote_policy_state(&self, security: &Security) -> BasicQuoteFeedPolicyState {
        let inner = self.inner.lock().await;
        let cache_present = inner.snapshots.get(security).is_some();
        let active = inner
            .feed_leases
            .has_active_lease(security, &MarketDataFeed::BasicQuote);
        if active {
            if inner.basic_quote_partial_released.contains(security) {
                BasicQuoteFeedPolicyState::ReleaseRemovedOwnerOthersRemain
            } else if inner.basic_quote_refresh_failed.contains(security) {
                BasicQuoteFeedPolicyState::RefreshFailedLeaseRemains
            } else if cache_present {
                BasicQuoteFeedPolicyState::ActiveGuiLeaseCacheHit
            } else if inner.basic_quote_refresh_attempted.contains(security) {
                BasicQuoteFeedPolicyState::ActiveGuiLeaseCacheMissRefreshAttempted
            } else {
                BasicQuoteFeedPolicyState::NoActiveGuiLease { cache_present }
            }
        } else if inner.basic_quote_final_released.contains(security) {
            BasicQuoteFeedPolicyState::AllOwnersReleasedIntentInactive { cache_present }
        } else {
            BasicQuoteFeedPolicyState::NoActiveGuiLease { cache_present }
        }
    }

    /// Release feed leases for a specific owner (called from IPC session).
    pub async fn release_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        {
            let mut inner = self.inner.lock().await;
            for feed in &feeds {
                let released = inner.feed_leases.release(owner, &security, feed);
                if released && feed == &MarketDataFeed::BasicQuote {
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
                                "scheduled BasicQuote delayed unsubscribe"
                            );
                        }
                    }
                }
                if released && feed == &MarketDataFeed::OrderBook {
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
                                "scheduled OrderBook delayed unsubscribe"
                            );
                        }
                    }
                }
                if released && feed == &MarketDataFeed::Ticker {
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
                                "scheduled Ticker delayed unsubscribe"
                            );
                        }
                    }
                }
                if released && feed == &MarketDataFeed::Timeline {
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
                                "scheduled Timeline delayed unsubscribe"
                            );
                        }
                    }
                }
                if released {
                    if let MarketDataFeed::Kline { period } = feed {
                        let key = (security.clone(), *period);
                        if inner
                            .feed_leases
                            .has_active_lease(&security, &MarketDataFeed::Kline { period: *period })
                        {
                            // partial release - other owners remain, no action
                        } else {
                            inner.kline_pending_unsubscribes.remove(&key);
                            if inner.kline_opend_subscribed.contains(&key) {
                                let due_at = Instant::now() + self.kline_unsub_delay;
                                inner.kline_pending_unsubscribes.insert(key, due_at);
                                tracing::debug!(
                                    ?security,
                                    ?period,
                                    delay_ms = self.kline_unsub_delay.as_millis(),
                                    "scheduled Kline delayed unsubscribe"
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(self.symbol_view(security).await)
    }
}
