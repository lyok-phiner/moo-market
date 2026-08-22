//! Daemon-owned OpenD watchlist discovery and cache coordination.
//!
//! This module owns configured cache policy, rate-limited remote group/member reads,
//! and configured-group resolution. It does not perform mutations or feed refreshes.

use std::{sync::Arc, time::Duration};

use crate::daemon::{
    view::{is_basic_subscribed, watchlist_view_from_snapshot},
    watchlist_cache::CustomGroupCache,
    DaemonWatchlistClient, WatchlistBootstrapMode, WatchlistGroupSelection,
};
use moo::{
    api::{Security, WatchlistGroup, WatchlistSnapshot, WatchlistView},
    MarketDataFeed, MooError,
};

use super::DaemonService;

impl DaemonService {
    pub(crate) async fn static_metadata_snapshot(
        &self,
    ) -> Result<Arc<crate::daemon::static_metadata::StaticMetadataSnapshot>, MooError> {
        let repository = self.static_metadata.clone();
        repository.get_snapshot().await
    }

    pub async fn configure_watchlist(
        &self,
        groups: WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
        custom_group_cache_ttl_ms: u64,
    ) {
        let mut inner = self.inner.lock().await;
        inner.watchlist_groups = groups;
        inner.watchlist_max_groups = max_groups;
        inner.watchlist_bootstrap_mode = mode;
        inner.custom_group_cache_ttl = Duration::from_millis(custom_group_cache_ttl_ms);
    }

    pub async fn invalidate_custom_group_cache(&self) {
        self.inner.lock().await.custom_group_cache = None;
    }

    /// Returns the daemon-authoritative cached group list. Static metadata is
    /// not TTL-refreshed: only an explicit force refresh may call OpenD.
    pub(crate) async fn list_custom_groups_cached(
        &self,
        force_refresh: bool,
    ) -> Result<Vec<WatchlistGroup>, MooError> {
        {
            let inner = self.inner.lock().await;
            if !force_refresh {
                if let Some(ref cache) = inner.custom_group_cache {
                    tracing::debug!(
                        target = "static_cache",
                        stage = "STATIC_CACHE_L1_HIT",
                        groups = cache.groups().len(),
                        "STATIC_CACHE_L1_HIT"
                    );
                    return Ok(cache.groups().to_vec());
                }
            }
        }
        let groups = list_custom_groups(self.client.as_ref()).await?;
        let mut inner = self.inner.lock().await;
        inner.custom_group_cache = Some(CustomGroupCache::new(groups.clone()));
        tracing::info!(
            target = "static_cache",
            stage = "OPEND_STATIC_FETCH_ACTUAL",
            kind = "group_list",
            groups = groups.len(),
            "OPEND_STATIC_FETCH_ACTUAL"
        );
        Ok(groups)
    }

    /// Validates a custom group exists, using cache if possible.
    pub(crate) async fn validate_custom_group_cached(
        &self,
        group_name: &str,
        force_refresh: bool,
    ) -> Result<WatchlistGroup, MooError> {
        let groups = self.list_custom_groups_cached(force_refresh).await?;
        let group = groups
            .into_iter()
            .find(|g| g.name == group_name)
            .ok_or_else(|| {
                MooError::InvalidConfig(format!("Custom group '{group_name}' does not exist"))
            })?;
        Ok(group)
    }

    pub async fn watchlist_snapshot(&self) -> WatchlistSnapshot {
        self.inner.lock().await.watchlist_snapshot.clone()
    }

    /// S2 warm bootstrap reads bounded legacy cached SymbolViews without
    /// acquiring leases or issuing OpenD requests.
    pub async fn warm_cached_symbol_views(&self, symbols: &[Security]) -> Vec<moo::SymbolView> {
        let mut views = Vec::with_capacity(symbols.len());
        for symbol in symbols.iter().take(64).cloned() {
            views.push(self.symbol_view(symbol).await);
        }
        views
    }

    pub async fn watchlist_view(&self) -> WatchlistView {
        let inner = self.inner.lock().await;
        watchlist_view_from_snapshot(
            &inner.watchlist_snapshot,
            |security| inner.snapshots.get(security).cloned(),
            |security, _sub_type| {
                is_basic_subscribed(&inner.table, &inner.restored_subscriptions, security)
            },
            |security| {
                inner
                    .feed_leases
                    .has_active_lease(security, &MarketDataFeed::BasicQuote)
            },
        )
    }

    pub async fn fetch_watchlist_groups_from_opend(
        &self,
        filter: moo::WatchlistGroupFilter,
    ) -> Result<moo::GetWatchlistGroupsResult, MooError> {
        // Check rate-limit state for group-discovery (3222) requests.
        let group_key = format!("watchlist_groups:{filter:?}");
        let now = std::time::Instant::now();
        let connection_id = self.opend_status().await.generation;

        // Phase 1: check eligibility and acquire single-flight slot.
        let acquired = {
            let mut state = self.rate_limit_state.lock().await;
            let snapshot = crate::daemon::request_timeline::RateLimitStateSnapshot::from_state(
                &state, &group_key, now,
            );
            if snapshot.is_rate_limited {
                // Local rate-limited rejection; emit timeline event.
                self.request_timeline
                    .lock()
                    .await
                    .record_local_rate_limited(3222, &group_key, snapshot, connection_id, None);
                tracing::warn!(
                    filter = ?filter,
                    "fetch_watchlist_groups_from_opend blocked by active rate limit"
                );
                return Err(MooError::RateLimited(
                    "GetUserSecurityGroup rate-limited; retry after quiet window".to_string(),
                ));
            }
            state.try_acquire_flight(&group_key, now)
        };

        if !acquired {
            // Another caller is already performing the retry.
            return Err(MooError::RateLimited(
                "GetUserSecurityGroup retry already in-flight; single-flight".to_string(),
            ));
        }

        let result = self.client.get_watchlist_groups(filter).await;
        let now_after = std::time::Instant::now();

        if let Err(ref err) = result {
            let msg = format!("{err}");
            let was_rate_limited = msg.contains("high frequency") || msg.contains("rate limit");

            // Emit timeline event for the remote request (success or failure).
            {
                let state = self.rate_limit_state.lock().await;
                let snapshot = crate::daemon::request_timeline::RateLimitStateSnapshot::from_state(
                    &state, &group_key, now_after,
                );
                self.request_timeline.lock().await.record_remote_request(
                    3222,
                    &group_key,
                    connection_id,
                    None,
                    snapshot,
                    msg.clone(),
                    state.retry_eligible_at(&group_key),
                );
            }

            if was_rate_limited {
                self.rate_limit_state
                    .lock()
                    .await
                    .complete_request(&group_key, now_after, true);
            } else {
                self.rate_limit_state
                    .lock()
                    .await
                    .release_flight(&group_key);
            }
        } else {
            // Success: emit timeline event and clear state.
            {
                let state = self.rate_limit_state.lock().await;
                let snapshot = crate::daemon::request_timeline::RateLimitStateSnapshot::from_state(
                    &state, &group_key, now_after,
                );
                self.request_timeline.lock().await.record_remote_request(
                    3222,
                    &group_key,
                    connection_id,
                    None,
                    snapshot,
                    "ok".to_string(),
                    None,
                );
            }
            self.rate_limit_state
                .lock()
                .await
                .complete_request(&group_key, now_after, false);
        }
        result
    }

    pub async fn get_watchlist_securities_from_opend(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> Result<moo::GetWatchlistSecuritiesResult, MooError> {
        // Check the one-daemon-lifetime cache first.
        let _ttl = self.inner.lock().await.custom_group_cache_ttl;
        if let Some(cached) = self
            .inner
            .lock()
            .await
            .custom_group_membership_cache
            .get(group_name.as_str())
            .and_then(|entry| entry.result())
        {
            tracing::debug!(
                target = "static_cache",
                group_name = group_name.as_str(),
                cache_hit = true,
                "get_watchlist_securities_from_opend cache hit"
            );
            // Emit local cache hit event.
            self.request_timeline
                .lock()
                .await
                .record_local_cache_hit(3213, group_name.as_str());
            return Ok(cached);
        }

        // Phase 1: check eligibility and acquire single-flight slot.
        let now = std::time::Instant::now();
        let connection_id = self.opend_status().await.generation;
        let acquired = {
            let mut state = self.rate_limit_state.lock().await;
            let snapshot = crate::daemon::request_timeline::RateLimitStateSnapshot::from_state(
                &state,
                group_name.as_str(),
                now,
            );
            if snapshot.is_rate_limited {
                // Local rate-limited rejection; emit timeline event.
                self.request_timeline
                    .lock()
                    .await
                    .record_local_rate_limited(
                        3213,
                        group_name.as_str(),
                        snapshot,
                        connection_id,
                        None,
                    );
                tracing::warn!(
                    group_name = group_name.as_str(),
                    "get_watchlist_securities_from_opend blocked by active rate limit"
                );
                return Err(MooError::RateLimited(
                    "GetUserSecurity rate-limited; retry after quiet window".to_string(),
                ));
            }
            state.try_acquire_flight(group_name.as_str(), now)
        };

        if !acquired {
            // Another caller is already performing the retry.
            return Err(MooError::RateLimited(
                "GetUserSecurity retry already in-flight; single-flight".to_string(),
            ));
        }

        let result = self
            .client
            .get_watchlist_securities(group_name.clone())
            .await;
        let now_after = std::time::Instant::now();

        match &result {
            Ok(ref r) => {
                self.inner
                    .lock()
                    .await
                    .custom_group_membership_cache
                    .insert(
                        group_name.as_str().to_string(),
                        crate::daemon::watchlist_cache::GroupMembershipCacheEntry::new(r.clone()),
                    );
                // Emit timeline event for successful remote request.
                {
                    let state = self.rate_limit_state.lock().await;
                    let snapshot =
                        crate::daemon::request_timeline::RateLimitStateSnapshot::from_state(
                            &state,
                            group_name.as_str(),
                            now_after,
                        );
                    self.request_timeline.lock().await.record_remote_request(
                        3213,
                        group_name.as_str(),
                        connection_id,
                        None,
                        snapshot,
                        "ok".to_string(),
                        None,
                    );
                }
                self.rate_limit_state.lock().await.complete_request(
                    group_name.as_str(),
                    now_after,
                    false,
                );
            }
            Err(err) => {
                let msg = format!("{err}");
                let was_rate_limited = msg.contains("high frequency") || msg.contains("rate limit");

                // Emit timeline event with result.
                {
                    let state = self.rate_limit_state.lock().await;
                    let snapshot =
                        crate::daemon::request_timeline::RateLimitStateSnapshot::from_state(
                            &state,
                            group_name.as_str(),
                            now_after,
                        );
                    let retry_at = state.retry_eligible_at(group_name.as_str());
                    self.request_timeline.lock().await.record_remote_request(
                        3213,
                        group_name.as_str(),
                        connection_id,
                        None,
                        snapshot,
                        msg.clone(),
                        retry_at,
                    );
                }

                if was_rate_limited {
                    self.rate_limit_state.lock().await.complete_request(
                        group_name.as_str(),
                        now_after,
                        true,
                    );
                } else {
                    self.rate_limit_state
                        .lock()
                        .await
                        .release_flight(group_name.as_str());
                }
            }
        }
        result
    }
    pub async fn reresolve_watchlist_group(
        &self,
    ) -> Result<crate::daemon::ValidatedWatchlistGroup, MooError> {
        {
            let mut inner = self.inner.lock().await;
            inner.watchlist_group = None;
            inner.custom_group_cache = None;
        }
        let configured = self.inner.lock().await.watchlist_group_config.clone();
        let groups = self
            .client
            .get_watchlist_groups(moo::WatchlistGroupFilter::Custom)
            .await?
            .groups;
        tracing::info!(
            group_count = groups.len(),
            groups = ?groups.iter().map(|group| (&group.name, &group.group_type)).collect::<Vec<_>>(),
            "OpenD custom-group discovery completed"
        );
        let resolved = crate::daemon::resolve_watchlist_target_group(&groups, configured.as_ref())?;
        self.inner.lock().await.watchlist_group = Some(resolved.name.clone());
        Ok(resolved)
    }
}

/// Group list from OpenD, owned by the remote cache module (non-mutation).
async fn list_custom_groups(
    client: &dyn DaemonWatchlistClient,
) -> Result<Vec<WatchlistGroup>, MooError> {
    client
        .get_user_security_groups_by_type(moo::WatchlistGroupTypeFilter::Custom)
        .await
}
