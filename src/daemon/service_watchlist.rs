use crate::{
    api::{
        CustomGroupMutationResult, CustomGroupSetResult, Security, WatchlistGroup, WatchlistItem,
        WatchlistModifyOp, WatchlistSnapshot,
    },
    daemon::{
        watchlist::modify_watchlist,
        watchlist_custom_groups::{
            add_symbols_to_custom_group, get_custom_group_symbols,
            remove_symbols_from_custom_group, set_custom_group_symbols_without_validation,
        },
        WatchlistBootstrapMode, WatchlistGroupSelection,
    },
    MooError,
};

use super::DaemonService;

impl DaemonService {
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
        let group_name = group.as_str().to_owned();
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
        let committed = publication.clone();
        drop(publication);
        let mut inner = self.inner.lock().await;
        let snapshot = inner.watchlist_snapshot.clone();
        super::service_resident_session_cache::mirror_membership(
            &mut inner,
            &group_name,
            &snapshot,
            committed.version,
        );
        Ok(committed)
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
