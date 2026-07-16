use std::collections::HashSet;

use super::DaemonService;
use crate::daemon::watchlist_cache::GroupMembershipCacheEntry;

impl DaemonService {
    pub async fn get_remote_custom_watchlist_groups(
        &self,
    ) -> Result<crate::WatchlistGroupsView, crate::MooError> {
        let remote = self.list_custom_groups_cached(false).await?;
        let mut groups = Vec::with_capacity(remote.len());
        for group in remote {
            let name = crate::WatchlistGroupName::new(group.name.clone())
                .map_err(|_| crate::MooError::UnexpectedResponse("invalid group name".into()))?;
            let count = self
                .get_exact_custom_watchlist_securities(name)
                .await?
                .securities
                .len();
            groups.push(crate::WatchlistGroupSummary {
                name: group.name,
                symbol_count: count,
            });
        }
        let total: usize = groups.iter().map(|group| group.symbol_count).sum();
        Ok(group_view(groups, total, total, true))
    }

    pub async fn get_exact_custom_watchlist_securities(
        &self,
        group_name: crate::WatchlistGroupName,
    ) -> Result<crate::GetWatchlistSecuritiesResult, crate::MooError> {
        let started = std::time::Instant::now();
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
                daemon_cache_latency_ms = started.elapsed().as_millis(),
                cache_hit = true,
                "Watchlist group membership cache lookup"
            );
            return Ok(cached);
        }
        let groups = self.list_custom_groups_cached(false).await?;
        let count = groups
            .iter()
            .filter(|group| group.name == group_name.as_str())
            .count();
        match count {
            0 => Err(crate::MooError::InvalidConfig(format!(
                "Watchlist group not found: {}",
                group_name.as_str()
            ))),
            1 => {
                let opend_started = std::time::Instant::now();
                let result = self
                    .get_watchlist_securities_from_opend(group_name.clone())
                    .await?;
                let opend_latency = opend_started.elapsed();
                self.inner
                    .lock()
                    .await
                    .custom_group_membership_cache
                    .insert(
                        group_name.as_str().to_string(),
                        GroupMembershipCacheEntry::new(result.clone()),
                    );
                tracing::debug!(
                    group_name = group_name.as_str(),
                    daemon_cache_latency_ms = started.elapsed().as_millis(),
                    opend_latency_ms = opend_latency.as_millis(),
                    cache_hit = false,
                    "Watchlist group membership fetched and cached"
                );
                Ok(result)
            }
            _ => Err(crate::MooError::InvalidConfig(format!(
                "Watchlist group is ambiguous: {}",
                group_name.as_str()
            ))),
        }
    }

    pub async fn get_watchlist_groups(&self) -> crate::WatchlistGroupsView {
        let snapshot = self.watchlist_snapshot().await;
        let total_symbols = snapshot.items.len();
        let deduped_symbols = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect::<HashSet<_>>()
            .len();
        let available = !matches!(snapshot.source, crate::WatchlistSource::Unavailable)
            && snapshot.load_status != crate::WatchlistLoadStatus::Failed;
        let groups = snapshot
            .groups
            .iter()
            .map(|group| crate::WatchlistGroupSummary {
                name: group.name.clone(),
                symbol_count: snapshot
                    .items
                    .iter()
                    .filter(|item| item.groups.iter().any(|name| name == &group.name))
                    .map(|item| item.security.clone())
                    .collect::<HashSet<_>>()
                    .len(),
            })
            .collect();
        group_view(groups, total_symbols, deduped_symbols, available)
    }
}

fn group_view(
    groups: Vec<crate::WatchlistGroupSummary>,
    total_symbols: usize,
    deduped_symbols: usize,
    available: bool,
) -> crate::WatchlistGroupsView {
    crate::WatchlistGroupsView {
        diagnostics: crate::WatchlistGroupsDiagnostics {
            source: crate::WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: groups.len(),
            total_symbols,
            deduped_symbols,
            group_metadata_available: available,
        },
        groups,
    }
}
