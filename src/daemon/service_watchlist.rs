use std::time::Duration;

use crate::{
    api::{
        CustomGroupMutationResult, CustomGroupSetResult, Security, WatchlistGroup, WatchlistItem,
        WatchlistModifyOp, WatchlistSnapshot, WatchlistView,
    },
    daemon::{
        view::{is_basic_subscribed, watchlist_view_from_snapshot},
        watchlist::modify_watchlist,
        watchlist_cache::CustomGroupCache,
        watchlist_custom_groups::{
            add_symbols_to_custom_group, get_custom_group_symbols, list_custom_groups,
            remove_symbols_from_custom_group, set_custom_group_symbols_without_validation,
        },
        WatchlistBootstrapMode, WatchlistGroupSelection,
    },
    MarketDataFeed, MooError,
};

use super::DaemonService;

impl DaemonService {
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

    /// Returns a copy of the cached group list if fresh, else fetches and caches.
    pub(crate) async fn list_custom_groups_cached(
        &self,
        force_refresh: bool,
    ) -> Result<Vec<WatchlistGroup>, MooError> {
        {
            let inner = self.inner.lock().await;
            if !force_refresh {
                if let Some(ref cache) = inner.custom_group_cache {
                    if cache.is_fresh(inner.custom_group_cache_ttl) {
                        return Ok(cache.groups().to_vec());
                    }
                }
            }
        }
        let groups = list_custom_groups(self.client.as_ref()).await?;
        let mut inner = self.inner.lock().await;
        inner.custom_group_cache = Some(CustomGroupCache::new(groups.clone()));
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
        filter: crate::WatchlistGroupFilter,
    ) -> Result<crate::GetWatchlistGroupsResult, MooError> {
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
        group_name: crate::WatchlistGroupName,
    ) -> Result<crate::GetWatchlistSecuritiesResult, MooError> {
        // Check the one-daemon-lifetime cache first.
        let ttl = self.inner.lock().await.custom_group_cache_ttl;
        if let Some(cached) = self
            .inner
            .lock()
            .await
            .custom_group_membership_cache
            .get(group_name.as_str())
            .and_then(|entry| entry.fresh_result(ttl))
        {
            tracing::debug!(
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

    pub async fn configured_watchlist_group(&self) -> Option<crate::WatchlistGroupName> {
        self.inner.lock().await.watchlist_group.clone()
    }

    pub async fn watchlist_membership_publication(
        &self,
    ) -> crate::daemon::watchlist_version::WatchlistMembershipPublication {
        self.watchlist_membership.lock().await.clone()
    }

    pub async fn commit_configured_watchlist_membership(
        &self,
        expected_version: u64,
        group: crate::WatchlistGroupName,
        ordered_members: Vec<crate::Security>,
        connection_generation: u64,
        source: crate::daemon::watchlist_version::WatchlistPublicationSource,
    ) -> Result<crate::daemon::watchlist_version::WatchlistMembershipPublication, MooError> {
        let mut publication = self.watchlist_membership.lock().await;
        publication
            .commit(
                expected_version,
                group,
                ordered_members,
                connection_generation,
                source,
            )
            .ok_or_else(|| {
                MooError::UnexpectedResponse("stale or invalid watchlist membership commit".into())
            })?;
        Ok(publication.clone())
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
            .get_watchlist_groups(crate::WatchlistGroupFilter::Custom)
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

    pub async fn modify_watchlist_foundation(
        &self,
        request: crate::ModifyWatchlistRequest,
    ) -> Result<crate::ModifyWatchlistResult, MooError> {
        crate::opend::watchlist::validate_modify_request(&request)?;
        let groups = self
            .client
            .get_watchlist_groups(crate::WatchlistGroupFilter::All)
            .await?;
        let matches: Vec<_> = groups
            .groups
            .iter()
            .filter(|group| group.name == request.group_name.as_str())
            .collect();
        let target = match matches.as_slice() {
            [] => {
                return Err(MooError::WatchlistGroupNotFound(
                    request.group_name.as_str().to_string(),
                ))
            }
            [group] => *group,
            _ => {
                return Err(MooError::WatchlistGroupAmbiguous(
                    request.group_name.as_str().to_string(),
                ))
            }
        };
        if target.group_type != crate::WatchlistGroupType::Custom {
            return Err(MooError::WatchlistSystemGroupReadOnly(
                request.group_name.as_str().to_string(),
            ));
        }
        self.client.modify_watchlist(request).await
    }

    pub async fn modify_configured_watchlist(
        &self,
        group_name: &str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Result<WatchlistSnapshot, MooError> {
        let (groups, max_groups, mode) = {
            let inner = self.inner.lock().await;
            (
                inner.watchlist_groups.clone(),
                inner.watchlist_max_groups,
                inner.watchlist_bootstrap_mode.clone(),
            )
        };
        self.modify_watchlist(group_name, op, securities, &groups, max_groups, mode)
            .await
    }

    pub async fn modify_watchlist(
        &self,
        group_name: &str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
        _groups: &WatchlistGroupSelection,
        _max_groups: usize,
        _mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        modify_watchlist(self.client.as_ref(), group_name, op, securities).await?;
        self.refresh_watchlist_runtime().await?;
        Ok(self.watchlist_snapshot().await)
    }

    pub async fn validate_configured_custom_group(
        &self,
        group_name: &str,
    ) -> Result<WatchlistGroup, MooError> {
        self.validate_custom_group_cached(group_name, false).await
    }

    pub async fn list_configured_custom_groups(&self) -> Result<Vec<WatchlistGroup>, MooError> {
        self.list_custom_groups_cached(false).await
    }

    pub async fn get_configured_custom_group_symbols(
        &self,
        group_name: &str,
    ) -> Result<Vec<WatchlistItem>, MooError> {
        get_custom_group_symbols(self.client.as_ref(), group_name).await
    }

    pub async fn add_symbols_to_configured_custom_group(
        &self,
        group_name: &str,
        symbols: Vec<Security>,
    ) -> Result<CustomGroupMutationResult, MooError> {
        let result = add_symbols_to_custom_group(self.client.as_ref(), group_name, symbols).await?;
        // Refresh internal watchlist snapshot and run market-state-gated refresh
        self.refresh_watchlist_runtime().await?;
        Ok(result)
    }

    pub async fn remove_symbols_from_configured_custom_group(
        &self,
        group_name: &str,
        symbols: Vec<Security>,
    ) -> Result<CustomGroupMutationResult, MooError> {
        let result =
            remove_symbols_from_custom_group(self.client.as_ref(), group_name, symbols).await?;
        // Refresh internal watchlist snapshot and run market-state-gated refresh
        self.refresh_watchlist_runtime().await?;
        Ok(result)
    }

    pub async fn set_configured_custom_group_symbols(
        &self,
        group_name: &str,
        symbols: Vec<Security>,
    ) -> Result<CustomGroupSetResult, MooError> {
        self.validate_custom_group_cached(group_name, false).await?;
        set_custom_group_symbols_without_validation(self.client.as_ref(), group_name, symbols).await
    }

    /// Read-only watchlist-group summary view.
    /// Reads current daemon watchlist snapshot only.
    /// Does not call OpenD, refresh the watchlist, or mutate daemon state.
    /// Watchlist-derived market-data view.
    /// Reads symbols from current daemon watchlist/custom group snapshot (no OpenD refresh).
    /// If `group_name` is None, returns data for all watchlist symbols.
    /// If `group_name` is Some(name), returns data only for that group.
    /// Delegates to `get_market_data_view()` for per-symbol snapshot + candles.
    pub async fn get_watchlist_market_data_view(
        &self,
        group_name: Option<String>,
        periods: Vec<crate::KlinePeriod>,
    ) -> crate::WatchlistMarketDataView {
        // Read current watchlist snapshot
        let snapshot = self.watchlist_snapshot().await;
        let group_found = match group_name {
            Some(ref name) => snapshot
                .items
                .iter()
                .any(|item| item.groups.iter().any(|g| g == name)),
            None => true,
        };
        let candidates: Vec<crate::Security> = if let Some(ref name) = group_name {
            snapshot
                .items
                .iter()
                .filter(|item| item.groups.iter().any(|g| g == name))
                .map(|item| item.security.clone())
                .collect()
        } else {
            snapshot
                .items
                .iter()
                .map(|item| item.security.clone())
                .collect()
        };

        let total_candidates = candidates.len();

        // Dedup by full Security identity
        let deduped: std::collections::HashSet<crate::Security> = candidates.into_iter().collect();
        let deduped_symbols = deduped.len();
        let symbols: Vec<crate::Security> = deduped.into_iter().collect();

        // Delegate to existing market-data view
        let market_view = self.get_market_data_view(symbols, periods).await;

        crate::WatchlistMarketDataView {
            symbol_count: market_view.results.len(),
            view: market_view,
            diagnostics: crate::WatchlistMarketDataViewDiagnostics {
                watchlist_source:
                    crate::WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
                group_name,
                group_found,
                total_candidates,
                deduped_symbols,
            },
        }
    }
}
