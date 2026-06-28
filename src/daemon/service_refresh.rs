use crate::{
    api::{SubType, WatchlistSnapshot},
    daemon::{
        watchlist::build_watchlist_snapshot, BootstrapSource, WatchlistBootstrapMode,
        WatchlistGroupSelection,
    },
    MooError,
};

use super::{
    compute_refresh_diff, DaemonService, FeedOwnership, RefreshStatus, RefreshWatchlistResult,
    StartupFeedAcquisitionResult, StartupFeedAction, StartupFeedDecision, StartupFeedStatus,
};

impl DaemonService {
    pub async fn bootstrap(
        &self,
        source: BootstrapSource,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<(), MooError> {
        match source {
            BootstrapSource::Watchlist => self
                .refresh_watchlist_and_subscribe(groups, max_groups, mode)
                .await
                .map(|_| ()),
            BootstrapSource::State | BootstrapSource::None => Ok(()),
        }
    }

    /// Runtime market-state-gated watchlist refresh.
    /// Refreshes watchlist from OpenD, builds candidate universe, queries
    /// Qot_GetMarketState = 3223, and subscribes only Open symbols.
    /// Returns structured result and stores it in status as last_refresh.
    pub async fn refresh_watchlist_runtime(
        &self,
    ) -> Result<crate::daemon::service::RefreshWatchlistResult, MooError> {
        // Step 1: Refresh watchlist from OpenD
        let (groups, max_groups, mode) = {
            let inner = self.inner.lock().await;
            (
                inner.watchlist_groups.clone(),
                inner.watchlist_max_groups,
                inner.watchlist_bootstrap_mode.clone(),
            )
        };
        let snapshot =
            build_watchlist_snapshot(self.client.as_ref(), &groups, max_groups, mode).await?;
        self.inner.lock().await.watchlist_snapshot = snapshot.clone();

        // Step 2: Build candidate universe from refreshed watchlist + persisted intent
        let mut symbols: Vec<crate::Security> = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect();
        let watchlist_candidates = symbols.len();

        // Merge persisted subscription intent from in-memory state
        let extra_candidates: Vec<crate::Security> = {
            let inner = self.inner.lock().await;
            inner
                .restored_subscriptions
                .iter()
                .map(|key| key.security.clone())
                .collect()
        };
        let existing: std::collections::HashSet<crate::Security> =
            symbols.iter().cloned().collect();
        for sym in &extra_candidates {
            if !existing.contains(sym) {
                symbols.push(sym.clone());
            }
        }
        let restored_candidates = extra_candidates.len();

        if symbols.is_empty() {
            let gating = StartupFeedAcquisitionResult {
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
            };
            let previous_universe = {
                let mut inner = self.inner.lock().await;
                std::mem::take(&mut inner.previous_refresh_universe)
            };
            let feed_owners = {
                let inner = self.inner.lock().await;
                inner.feed_owners.clone()
            };
            let new_universe = std::collections::HashSet::new();
            let diff = compute_refresh_diff(&previous_universe, &new_universe, &feed_owners);

            // Auto-release eligible symbols from previous universe
            let mut auto_release_requested: Vec<crate::Security> = Vec::new();
            let mut auto_release_skipped: Vec<crate::Security> = Vec::new();
            for sym in &diff.eligible_for_auto_release {
                let in_manual = diff.retained_by_manual.contains(sym);
                let in_persisted = diff.retained_by_persisted.contains(sym);
                if in_manual || in_persisted {
                    auto_release_skipped.push(sym.clone());
                    continue;
                }
                let key_basic = crate::daemon::subscription_table::SubscriptionKey::new(
                    sym.clone(),
                    crate::SubType::Basic,
                );
                {
                    let mut inner = self.inner.lock().await;
                    inner.restored_subscriptions.remove(&key_basic);
                    if let std::collections::hash_map::Entry::Occupied(mut entry) =
                        inner.feed_owners.entry(sym.clone())
                    {
                        entry.get_mut().remove(&FeedOwnership::StartupAuto);
                        entry.get_mut().remove(&FeedOwnership::RuntimeRefreshAuto);
                        if entry.get().is_empty() {
                            entry.remove();
                        }
                    }
                }
                self.schedule_or_run_unsubscribe(key_basic).await;
                auto_release_requested.push(sym.clone());
            }

            let mut diff = diff;
            diff.auto_release_requested = auto_release_requested;
            diff.auto_release_skipped = auto_release_skipped;

            let wr = crate::daemon::service::RefreshWatchlistResult { gating, diff };
            self.inner.lock().await.last_refresh = RefreshStatus::Success(wr.clone());
            return Ok(wr);
        }

        // Step 3: Market-state gating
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
            let action: StartupFeedAction;
            match dec.decision.state {
                MarketSessionState::Open => {
                    if dec.source == MarketSessionDecisionSource::PolicyFallback {
                        fallback_count += 1;
                    }
                    open_count += 1;
                    action = StartupFeedAction::SubscribeBasic;
                    self.restore_global_subscriptions(vec![(sym.clone(), crate::SubType::Basic)])
                        .await?;
                    self.add_feed_owner(sym, FeedOwnership::StartupAuto).await;
                }
                MarketSessionState::Closed => {
                    closed_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
                MarketSessionState::Unknown => {
                    unknown_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
            }
            result_decisions.push(StartupFeedDecision {
                security: sym.clone(),
                state: dec.decision.state,
                source: dec.source,
                action,
                reason: dec.decision.reason.clone(),
                raw_state: dec.raw_state,
            });
        }

        let gating = StartupFeedAcquisitionResult {
            total_candidates: symbols.len(),
            watchlist_candidates,
            restored_candidates,
            open: open_count as usize,
            closed: closed_count as usize,
            unknown: unknown_count as usize,
            fallback: fallback_count as usize,
            subscribed: open_count as usize,
            skipped: (closed_count + unknown_count) as usize,
            decisions: result_decisions,
        };

        let new_universe: std::collections::HashSet<crate::Security> =
            symbols.iter().cloned().collect();
        let previous_universe = {
            let mut inner = self.inner.lock().await;
            std::mem::take(&mut inner.previous_refresh_universe)
        };

        let feed_owners = {
            let inner = self.inner.lock().await;
            inner.feed_owners.clone()
        };

        let diff = compute_refresh_diff(&previous_universe, &new_universe, &feed_owners);
        let added_count = diff.added.len();
        let removed_count = diff.removed.len();
        let unchanged_count = diff.unchanged.len();

        // Auto-release: for eligible symbols, remove from restored subscriptions
        // and trigger delayed unsubscribe.
        let mut auto_release_requested: Vec<crate::Security> = Vec::new();
        let mut auto_release_skipped: Vec<crate::Security> = Vec::new();
        for sym in &diff.eligible_for_auto_release {
            // Only trigger release if not retained by Manual or PersistedIntent
            let in_manual = diff.retained_by_manual.contains(sym);
            let in_persisted = diff.retained_by_persisted.contains(sym);
            if in_manual || in_persisted {
                auto_release_skipped.push(sym.clone());
                continue;
            }
            // Remove from restored_subscriptions
            let key_basic = crate::daemon::subscription_table::SubscriptionKey::new(
                sym.clone(),
                crate::SubType::Basic,
            );
            {
                let mut inner = self.inner.lock().await;
                inner.restored_subscriptions.remove(&key_basic);
                // Remove auto ownership labels
                if let std::collections::hash_map::Entry::Occupied(mut entry) =
                    inner.feed_owners.entry(sym.clone())
                {
                    entry.get_mut().remove(&FeedOwnership::StartupAuto);
                    entry.get_mut().remove(&FeedOwnership::RuntimeRefreshAuto);
                    if entry.get().is_empty() {
                        entry.remove();
                    }
                }
            }
            // Schedule delayed unsubscribe (safe: only triggers if no remaining interests)
            self.schedule_or_run_unsubscribe(key_basic).await;
            auto_release_requested.push(sym.clone());
        }

        // Update diff with auto-release actions
        let mut diff = diff;
        diff.auto_release_requested = auto_release_requested;
        diff.auto_release_skipped = auto_release_skipped;
        let auto_release_requested_count = diff.auto_release_requested.len();
        let auto_release_skipped_count = diff.auto_release_skipped.len();

        // Store new universe for next diff
        self.inner.lock().await.previous_refresh_universe = new_universe;

        let wr = RefreshWatchlistResult { gating, diff };

        tracing::info!(
            total = wr.gating.total_candidates,
            watchlist = wr.gating.watchlist_candidates,
            restored = wr.gating.restored_candidates,
            open = wr.gating.open,
            closed = wr.gating.closed,
            subscribed = wr.gating.subscribed,
            skipped = wr.gating.skipped,
            added = added_count,
            removed = removed_count,
            unchanged = unchanged_count,
            auto_release_requested = auto_release_requested_count,
            auto_release_skipped = auto_release_skipped_count,
            "Runtime watchlist refresh completed"
        );

        self.inner.lock().await.last_refresh = RefreshStatus::Success(wr.clone());
        Ok(wr)
    }

    /// Refresh watchlist snapshot WITHOUT auto-subscribing.
    /// Used by startup feed acquisition which makes market-state-driven subscription decisions.
    pub async fn refresh_watchlist_only(
        &self,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        let snapshot =
            build_watchlist_snapshot(self.client.as_ref(), groups, max_groups, mode).await?;
        self.inner.lock().await.watchlist_snapshot = snapshot.clone();
        Ok(snapshot)
    }

    pub async fn refresh_watchlist_and_subscribe(
        &self,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        let snapshot =
            build_watchlist_snapshot(self.client.as_ref(), groups, max_groups, mode).await?;
        self.restore_global_subscriptions(
            snapshot
                .subscribed_from_watchlist
                .iter()
                .cloned()
                .map(|security| (security, SubType::Basic))
                .collect(),
        )
        .await?;
        self.inner.lock().await.watchlist_snapshot = snapshot.clone();
        Ok(snapshot)
    }

    /// Market-state-driven startup feed acquisition.
    /// Queries OpenD market state and subscribes only symbols classified as Open.
    /// `extra_candidates` are additional symbols (e.g. from persisted subscriptions)
    /// that should be considered alongside the watchlist universe.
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
            let action: StartupFeedAction;
            match dec.decision.state {
                MarketSessionState::Open => {
                    if dec.source == MarketSessionDecisionSource::PolicyFallback {
                        fallback_count += 1;
                    }
                    open_count += 1;
                    action = StartupFeedAction::SubscribeBasic;
                    self.restore_global_subscriptions(vec![(sym.clone(), crate::SubType::Basic)])
                        .await?;
                    self.add_feed_owner(sym, FeedOwnership::StartupAuto).await;
                }
                MarketSessionState::Closed => {
                    closed_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
                MarketSessionState::Unknown => {
                    unknown_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
            }
            result_decisions.push(StartupFeedDecision {
                security: sym.clone(),
                state: dec.decision.state,
                source: dec.source,
                action,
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
            subscribed: open_count as usize,
            skipped: (closed_count + unknown_count) as usize,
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

    /// Add a feed ownership label for a security.
    async fn add_feed_owner(&self, security: &crate::Security, owner: FeedOwnership) {
        self.inner
            .lock()
            .await
            .feed_owners
            .entry(security.clone())
            .or_insert_with(std::collections::HashSet::new)
            .insert(owner);
    }

    /// Remove a feed ownership label for a security.
    /// Test-only: set the previous refresh universe for diff testing.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_set_previous_refresh_universe(
        &self,
        universe: std::collections::HashSet<crate::Security>,
    ) {
        self.inner.lock().await.previous_refresh_universe = universe;
    }

    /// Test-only: replace the current watchlist snapshot.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_set_watchlist_snapshot(&self, snapshot: crate::WatchlistSnapshot) {
        self.inner.lock().await.watchlist_snapshot = snapshot;
    }

    /// Test-only: add a restored subscription entry.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_add_restored_subscription(
        &self,
        security: crate::Security,
        sub_type: crate::SubType,
    ) {
        let key = crate::daemon::subscription_table::SubscriptionKey::new(security, sub_type);
        self.inner.lock().await.restored_subscriptions.insert(key);
    }

    /// Test-only: check if a security is in restored subscriptions.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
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

    /// Test-only: add a feed owner for a security.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_add_feed_owner(&self, security: crate::Security, owner: FeedOwnership) {
        self.inner
            .lock()
            .await
            .feed_owners
            .entry(security)
            .or_insert_with(std::collections::HashSet::new)
            .insert(owner);
    }

    /// Test-only: get feed owners for a security.
    /// This is intentionally public for integration test access.
    /// Do not use in production IPC paths.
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

    /// Set diagnostic override flags for operational safety visibility.
    pub async fn set_diagnostics(&self, diagnostics: crate::daemon::DaemonDiagnosticsStatus) {
        self.inner.lock().await.diagnostics = diagnostics;
    }

    /// Set startup feed status to Failed. Called from daemon binary on acquisition failure.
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
