use crate::daemon::{
    watchlist::build_watchlist_snapshot, BootstrapSource, WatchlistBootstrapMode,
    WatchlistGroupSelection,
};
use moo::{
    api::{SubType, WatchlistSnapshot},
    MooError,
};

use super::{
    compute_refresh_diff, DaemonService, FeedOwnership, RefreshStatus, RefreshWatchlistResult,
    StartupFeedAcquisitionResult, StartupFeedAction, StartupFeedDecision,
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

    pub async fn refresh_watchlist_runtime(
        &self,
    ) -> Result<crate::daemon::service::RefreshWatchlistResult, MooError> {
        // Step 1: Refresh watchlist from OpenD
        let (groups, _max_groups, _mode) = {
            let inner = self.inner.lock().await;
            (
                inner.watchlist_groups.clone(),
                inner.watchlist_max_groups,
                inner.watchlist_bootstrap_mode.clone(),
            )
        };
        let snapshot = {
            let repo = self.static_metadata_snapshot().await?;
            let selected = repo
                .groups
                .iter()
                .filter(|g| match &groups {
                    WatchlistGroupSelection::All => true,
                    WatchlistGroupSelection::Names(names) => names.contains(&g.name),
                })
                .cloned()
                .collect::<Vec<_>>();
            let items = selected
                .iter()
                .flat_map(|g| {
                    repo.members_by_group
                        .get(&g.name)
                        .into_iter()
                        .flat_map(|r| r.securities.clone())
                })
                .collect::<Vec<_>>();
            moo::WatchlistSnapshot {
                source: moo::WatchlistSource::SelectedCustomGroups,
                load_status: moo::WatchlistLoadStatus::Complete,
                groups: selected,
                items,
                ignored_for_subscription: Vec::new(),
                subscribed_from_watchlist: Vec::new(),
                warnings: Vec::new(),
            }
        };
        {
            let mut inner = self.inner.lock().await;
            inner.watchlist_snapshot = snapshot.clone();
            // P237: candle universe covers the entire current watchlist — no
            // first-four truncation. Snapshot fencing generation advances only
            // when the desired symbol set actually changes.
            let candle_symbols: Vec<_> = snapshot
                .items
                .iter()
                .map(|item| item.security.clone())
                .collect();
            let diff = inner.candle_universe.transition(candle_symbols);
            tracing::info!(
                target = "candle_lifecycle",
                generation = inner.candle_universe.generation,
                added = diff.added.len(),
                removed = diff.removed.len(),
                order_changed = diff.order_changed,
                "CANDLE_RUNTIME_UNIVERSE_TRANSITION"
            );
        }

        // Step 2: Build candidate universe from refreshed watchlist + persisted intent
        let mut symbols: Vec<moo::Security> = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect();
        let watchlist_candidates = symbols.len();

        // Merge persisted subscription intent from in-memory state
        let extra_candidates: Vec<moo::Security> = {
            let inner = self.inner.lock().await;
            inner
                .restored_subscriptions
                .iter()
                .map(|key| key.security.clone())
                .collect()
        };
        let existing: std::collections::HashSet<moo::Security> = symbols.iter().cloned().collect();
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
            let mut auto_release_requested: Vec<moo::Security> = Vec::new();
            let mut auto_release_skipped: Vec<moo::Security> = Vec::new();
            for sym in &diff.eligible_for_auto_release {
                let in_manual = diff.retained_by_manual.contains(sym);
                let in_persisted = diff.retained_by_persisted.contains(sym);
                if in_manual || in_persisted {
                    auto_release_skipped.push(sym.clone());
                    continue;
                }
                let key_basic = moo_subscription_runtime::SubscriptionKey::new(
                    sym.clone(),
                    moo::SubType::Basic,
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
            self.restore_global_subscriptions(vec![(sym.clone(), moo::SubType::Basic)])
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

        let gating = StartupFeedAcquisitionResult {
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

        let new_universe: std::collections::HashSet<moo::Security> =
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
        let mut auto_release_requested: Vec<moo::Security> = Vec::new();
        let mut auto_release_skipped: Vec<moo::Security> = Vec::new();
        for sym in &diff.eligible_for_auto_release {
            // Only trigger release if not retained by Manual or PersistedIntent
            let in_manual = diff.retained_by_manual.contains(sym);
            let in_persisted = diff.retained_by_persisted.contains(sym);
            if in_manual || in_persisted {
                auto_release_skipped.push(sym.clone());
                continue;
            }
            // Remove from restored_subscriptions
            let key_basic =
                moo_subscription_runtime::SubscriptionKey::new(sym.clone(), moo::SubType::Basic);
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

    pub async fn refresh_watchlist_only(
        &self,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        let metadata = self.static_metadata_snapshot().await?;
        let snapshot = build_watchlist_snapshot(&metadata, groups, max_groups, mode)?;
        self.inner.lock().await.watchlist_snapshot = snapshot.clone();
        Ok(snapshot)
    }

    pub async fn refresh_watchlist_and_subscribe(
        &self,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        let metadata = self.static_metadata_snapshot().await?;
        let snapshot = build_watchlist_snapshot(&metadata, groups, max_groups, mode)?;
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

    pub(crate) async fn add_feed_owner(&self, security: &moo::Security, owner: FeedOwnership) {
        self.inner
            .lock()
            .await
            .feed_owners
            .entry(security.clone())
            .or_insert_with(std::collections::HashSet::new)
            .insert(owner);
    }
}
