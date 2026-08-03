use crate::daemon::{
    watchlist::modify_watchlist,
    watchlist_custom_groups::{
        add_symbols_to_custom_group, get_custom_group_symbols, remove_symbols_from_custom_group,
        set_custom_group_symbols_without_validation,
    },
    WatchlistBootstrapMode, WatchlistGroupSelection,
};
use moo::{
    api::{
        CustomGroupMutationResult, CustomGroupSetResult, Security, WatchlistGroup, WatchlistItem,
        WatchlistModifyOp, WatchlistSnapshot,
    },
    MooError,
};

use super::DaemonService;

impl DaemonService {
    pub async fn configured_watchlist_group(&self) -> Option<moo::WatchlistGroupName> {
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
        group: moo::WatchlistGroupName,
        ordered_members: Vec<moo::Security>,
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
        inner
            .market_data
            .mirror_membership(&group_name, &snapshot, committed.version);
        Ok(committed)
    }

    pub async fn modify_watchlist_foundation(
        &self,
        request: moo::ModifyWatchlistRequest,
    ) -> Result<moo::ModifyWatchlistResult, MooError> {
        moo::opend::watchlist::validate_modify_request(&request)?;
        let groups = self
            .client
            .get_watchlist_groups(moo::WatchlistGroupFilter::All)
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
        if target.group_type != moo::WatchlistGroupType::Custom {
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
        periods: Vec<moo::KlinePeriod>,
    ) -> moo::WatchlistMarketDataView {
        // Read current watchlist snapshot
        let snapshot = self.watchlist_snapshot().await;
        let group_found = match group_name {
            Some(ref name) => snapshot
                .items
                .iter()
                .any(|item| item.groups.iter().any(|g| g == name)),
            None => true,
        };
        let candidates: Vec<moo::Security> = if let Some(ref name) = group_name {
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
        let deduped: std::collections::HashSet<moo::Security> = candidates.into_iter().collect();
        let deduped_symbols = deduped.len();
        let symbols: Vec<moo::Security> = deduped.into_iter().collect();

        // Delegate to existing market-data view
        let market_view = self.get_market_data_view(symbols, periods).await;

        moo::WatchlistMarketDataView {
            symbol_count: market_view.results.len(),
            view: market_view,
            diagnostics: moo::WatchlistMarketDataViewDiagnostics {
                watchlist_source:
                    moo::WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
                group_name,
                group_found,
                total_candidates,
                deduped_symbols,
            },
        }
    }
}

// ===================== 000S.23 WatchlistCapability =========================
// Thin daemon-core adapter: delegates to the existing watchlist/configured-
// groups service methods (which own the orchestration). No market-data or
// subscription logic; no OpenD request side effects beyond the existing
// methods; no cache duplication.

impl crate::daemon::WatchlistCapability for crate::daemon::DaemonService {
    fn watchlist_snapshot(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = moo_domain::WatchlistSnapshot> + Send + '_>,
    > {
        Box::pin(async move { self.watchlist_snapshot().await })
    }

    fn watchlist_view(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = moo_domain::WatchlistView> + Send + '_>>
    {
        Box::pin(async move { self.watchlist_view().await })
    }

    fn configured_watchlist_group(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo::WatchlistGroupName>> + Send + '_>,
    > {
        Box::pin(async move { self.configured_watchlist_group().await })
    }

    fn opend_connection_generation(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = u64> + Send + '_>> {
        Box::pin(async move { self.opend_status().await.generation })
    }

    fn get_watchlist_securities_from_opend(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo::GetWatchlistSecuritiesResult, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_watchlist_securities_from_opend(group_name).await })
    }

    fn watchlist_membership_publication(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = moo_domain::WatchlistMembershipPublication>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.watchlist_membership_publication().await })
    }

    fn commit_configured_watchlist_membership(
        &self,
        expected_version: u64,
        group: moo::WatchlistGroupName,
        ordered_members: Vec<moo::Security>,
        connection_generation: u64,
        source: moo_domain::WatchlistPublicationSource,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::WatchlistMembershipPublication, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.commit_configured_watchlist_membership(
                expected_version,
                group,
                ordered_members,
                connection_generation,
                source,
            )
            .await
        })
    }

    fn modify_watchlist_foundation(
        &self,
        request: moo::ModifyWatchlistRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::ModifyWatchlistResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.modify_watchlist_foundation(request).await })
    }

    fn fetch_watchlist_groups_from_opend(
        &self,
        filter: moo::WatchlistGroupFilter,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::GetWatchlistGroupsResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.fetch_watchlist_groups_from_opend(filter).await })
    }

    fn get_exact_custom_watchlist_securities(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo::GetWatchlistSecuritiesResult, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_exact_custom_watchlist_securities(group_name).await })
    }

    fn get_remote_custom_watchlist_groups(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo_domain::WatchlistGroupsView, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_remote_custom_watchlist_groups().await })
    }

    fn refresh_watchlist_runtime(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::RefreshWatchlistResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.refresh_watchlist_runtime().await })
    }

    fn list_configured_custom_groups(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<moo::WatchlistGroup>, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.list_configured_custom_groups().await })
    }

    fn get_configured_custom_group_symbols<'a>(
        &'a self,
        group_name: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<moo::WatchlistItem>, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_configured_custom_group_symbols(group_name).await })
    }

    fn add_symbols_to_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupMutationResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.add_symbols_to_configured_custom_group(group_name, symbols)
                .await
        })
    }

    fn remove_symbols_from_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupMutationResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.remove_symbols_from_configured_custom_group(group_name, symbols)
                .await
        })
    }

    fn reorder_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        security: moo::Security,
        direction: moo::WatchlistMoveDirection,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::WatchlistReorderResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.reorder_configured_custom_group(group_name, security, direction)
                .await
        })
    }

    fn set_configured_custom_group_symbols<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupSetResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.set_configured_custom_group_symbols(group_name, symbols)
                .await
        })
    }

    fn modify_configured_watchlist<'a>(
        &'a self,
        group_name: &'a str,
        op: moo::WatchlistModifyOp,
        securities: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo_domain::WatchlistSnapshot, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.modify_configured_watchlist(group_name, op, securities)
                .await
        })
    }
}
