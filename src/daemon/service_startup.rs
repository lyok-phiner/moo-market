use crate::MooError;

use super::{
    DaemonService, FeedOwnership, StartupFeedAcquisitionResult, StartupFeedAction,
    StartupFeedDecision, StartupFeedStatus,
};

impl DaemonService {
    pub async fn startup_feed_acquisition(
        &self,
        extra_candidates: &[crate::Security],
    ) -> Result<StartupFeedAcquisitionResult, MooError> {
        let snapshot = self.watchlist_snapshot().await;
        let mut symbols: Vec<crate::Security> = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect();
        let watchlist_candidates = symbols.len();
        let existing: std::collections::HashSet<crate::Security> =
            symbols.iter().cloned().collect();
        for sym in extra_candidates {
            if !existing.contains(sym) {
                symbols.push(sym.clone());
            }
        }
        let restored_candidates = extra_candidates.len();
        // Label persisted intent candidates (even if not Open — ownership marks intent)
        for sym in extra_candidates {
            self.inner
                .lock()
                .await
                .feed_owners
                .entry(sym.clone())
                .or_insert_with(std::collections::HashSet::new)
                .insert(FeedOwnership::PersistedIntent);
        }
        if symbols.is_empty() {
            return Ok(StartupFeedAcquisitionResult {
                total_candidates: 0,
                watchlist_candidates,
                restored_candidates,
                open: 0,
                closed: 0,
                unknown: 0,
                fallback: 0,
                subscribed: 0,
                skipped: 0,
                decisions: Vec::new(),
            });
        }

        let provider = crate::daemon::runtime_policy::OpenDMarketSessionProvider::new(
            self.client.clone(),
            crate::daemon::runtime_policy::MarketSessionPolicy::default(),
        );
        let provider_decisions = provider.decide_for_symbols(&symbols).await;

        use crate::daemon::runtime_policy::{MarketSessionDecisionSource, MarketSessionState};

        let mut open_count = 0u64;
        let mut closed_count = 0u64;
        let mut unknown_count = 0u64;
        let mut fallback_count = 0u64;
        let mut result_decisions = Vec::new();

        for (sym, dec) in symbols.iter().zip(provider_decisions.iter()) {
            // RS1m recovery (000O.10): watchlist/RS-tracked candidates must hold
            // the BasicQuote lease regardless of market-session state. Closed or
            // Unknown states suppress minute computation (no bars until Open)
            // but must NOT suppress the required feed lease, which would
            // permanently starve the RS runtime once the market opens.
            match dec.decision.state {
                MarketSessionState::Open => {
                    if dec.source == MarketSessionDecisionSource::PolicyFallback {
                        fallback_count += 1;
                    }
                    open_count += 1;
                }
                MarketSessionState::Closed => {
                    closed_count += 1;
                }
                MarketSessionState::Unknown => {
                    unknown_count += 1;
                }
            }
            self.restore_global_subscriptions(vec![(sym.clone(), crate::SubType::Basic)])
                .await?;
            self.add_feed_owner(sym, FeedOwnership::StartupAuto).await;
            result_decisions.push(StartupFeedDecision {
                security: sym.clone(),
                state: dec.decision.state,
                source: dec.source,
                action: StartupFeedAction::SubscribeBasic,
                reason: dec.decision.reason.clone(),
                raw_state: dec.raw_state,
            });
        }

        let result = StartupFeedAcquisitionResult {
            total_candidates: symbols.len(),
            watchlist_candidates,
            restored_candidates,
            open: open_count as usize,
            closed: closed_count as usize,
            unknown: unknown_count as usize,
            fallback: fallback_count as usize,
            subscribed: symbols.len(),
            skipped: 0,
            decisions: result_decisions,
        };

        tracing::info!(
            total = result.total_candidates,
            watchlist = result.watchlist_candidates,
            restored = result.restored_candidates,
            open = result.open,
            closed = result.closed,
            unknown = result.unknown,
            fallback = result.fallback,
            subscribed = result.subscribed,
            skipped = result.skipped,
            "Startup feed acquisition completed"
        );

        self.inner.lock().await.startup_feed_result = StartupFeedStatus::Success(result.clone());
        Ok(result)
    }

    pub async fn test_set_previous_refresh_universe(
        &self,
        universe: std::collections::HashSet<crate::Security>,
    ) {
        self.inner.lock().await.previous_refresh_universe = universe;
    }

    pub async fn test_set_watchlist_snapshot(&self, snapshot: crate::WatchlistSnapshot) {
        self.inner.lock().await.watchlist_snapshot = snapshot;
    }

    pub async fn test_add_restored_subscription(
        &self,
        security: crate::Security,
        sub_type: crate::SubType,
    ) {
        let key = crate::daemon::subscription_table::SubscriptionKey::new(security, sub_type);
        self.inner.lock().await.restored_subscriptions.insert(key);
    }

    pub async fn test_is_restored_subscription(
        &self,
        security: &crate::Security,
        sub_type: crate::SubType,
    ) -> bool {
        let key =
            crate::daemon::subscription_table::SubscriptionKey::new(security.clone(), sub_type);
        self.inner
            .lock()
            .await
            .restored_subscriptions
            .contains(&key)
    }

    pub async fn test_add_feed_owner(&self, security: crate::Security, owner: FeedOwnership) {
        self.inner
            .lock()
            .await
            .feed_owners
            .entry(security)
            .or_insert_with(std::collections::HashSet::new)
            .insert(owner);
    }

    pub async fn test_get_feed_owners(
        &self,
        security: &crate::Security,
    ) -> std::collections::HashSet<FeedOwnership> {
        self.inner
            .lock()
            .await
            .feed_owners
            .get(security)
            .cloned()
            .unwrap_or_default()
    }

    #[allow(dead_code)]
    async fn remove_feed_owner(&self, security: &crate::Security, owner: FeedOwnership) {
        let mut inner = self.inner.lock().await;
        if let std::collections::hash_map::Entry::Occupied(mut entry) =
            inner.feed_owners.entry(security.clone())
        {
            entry.get_mut().remove(&owner);
            if entry.get().is_empty() {
                entry.remove();
            }
        }
    }

    pub async fn set_diagnostics(&self, diagnostics: crate::daemon::DaemonDiagnosticsStatus) {
        self.inner.lock().await.diagnostics = diagnostics;
    }

    pub async fn set_watchlist_group_config(&self, group: Option<crate::WatchlistGroupName>) {
        self.inner.lock().await.watchlist_group_config = group;
    }

    pub async fn set_watchlist_group(&self, group: Option<crate::WatchlistGroupName>) {
        self.inner.lock().await.watchlist_group = group;
    }

    pub async fn set_startup_feed_failed(
        &self,
        kind: crate::daemon::service::StartupFeedFailureKind,
        message: String,
    ) {
        let previous = self.inner.lock().await.startup_feed_result.clone();
        let previous_present = matches!(previous, StartupFeedStatus::Success(_));
        self.inner.lock().await.startup_feed_result =
            StartupFeedStatus::Failed(crate::daemon::service::StartupFeedFailure {
                kind,
                message,
                previous_result_present: previous_present,
                failed_at_unix_ms: Some(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as i64,
                ),
            });
    }
}
