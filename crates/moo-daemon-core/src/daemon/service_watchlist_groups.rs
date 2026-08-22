use std::collections::HashSet;

use super::DaemonService;
use crate::daemon::watchlist_cache::GroupMembershipCacheEntry;

impl DaemonService {
    pub async fn get_remote_custom_watchlist_groups(
        &self,
    ) -> Result<moo::WatchlistGroupsView, moo::MooError> {
        // Single Repository snapshot for the whole group summary. P196A: even
        // though the snapshot may hold System groups, this API returns only the
        // Custom group summary (filtered locally; no OpenD fallback).
        let snapshot = self.static_metadata_snapshot().await?;
        let groups: Vec<moo::WatchlistGroupSummary> = snapshot
            .groups
            .iter()
            .filter(|group| group.group_type == moo::WatchlistGroupType::Custom)
            .map(|group| moo::WatchlistGroupSummary {
                name: group.name.clone(),
                symbol_count: snapshot
                    .members_by_group
                    .get(&group.name)
                    .map(|r| r.securities.len())
                    .unwrap_or(0),
            })
            .collect();
        let total: usize = groups.iter().map(|g| g.symbol_count).sum();
        Ok(group_view(groups, total, total, true))
    }

    pub async fn get_exact_custom_watchlist_securities(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> Result<moo::GetWatchlistSecuritiesResult, moo::MooError> {
        let started = std::time::Instant::now();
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
                group_name = group_name.as_str(),
                daemon_cache_latency_ms = started.elapsed().as_millis(),
                cache_hit = true,
                "Watchlist group membership cache lookup"
            );
            return Ok(cached);
        }
        // Single Repository snapshot: group existence + membership both derive
        // from the custom-only authority. P196A: resolve only among Custom groups
        // so a System group name is not returned as a Custom group. No fallback.
        let snapshot = self.static_metadata_snapshot().await?;
        let count = snapshot
            .groups
            .iter()
            .filter(|group| {
                group.name == group_name.as_str()
                    && group.group_type == moo::WatchlistGroupType::Custom
            })
            .count();
        match count {
            0 => Err(moo::MooError::InvalidConfig(format!(
                "Watchlist group not found: {}",
                group_name.as_str()
            ))),
            1 => {
                let result = snapshot
                    .members_by_group
                    .get(group_name.as_str())
                    .cloned()
                    .unwrap_or_else(|| moo::GetWatchlistSecuritiesResult {
                        group_name: group_name.clone(),
                        securities: Vec::new(),
                    });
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
                    cache_hit = false,
                    "Watchlist group membership derived from static metadata"
                );
                Ok(result)
            }
            _ => Err(moo::MooError::InvalidConfig(format!(
                "Watchlist group is ambiguous: {}",
                group_name.as_str()
            ))),
        }
    }

    pub async fn get_watchlist_groups(&self) -> moo::WatchlistGroupsView {
        let snapshot = self.watchlist_snapshot().await;
        let total_symbols = snapshot.items.len();
        let deduped_symbols = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect::<HashSet<_>>()
            .len();
        let available = !matches!(snapshot.source, moo::WatchlistSource::Unavailable)
            && snapshot.load_status != moo::WatchlistLoadStatus::Failed;
        let groups = snapshot
            .groups
            .iter()
            .map(|group| moo::WatchlistGroupSummary {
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
    groups: Vec<moo::WatchlistGroupSummary>,
    total_symbols: usize,
    deduped_symbols: usize,
    available: bool,
) -> moo::WatchlistGroupsView {
    moo::WatchlistGroupsView {
        diagnostics: moo::WatchlistGroupsDiagnostics {
            source: moo::WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: groups.len(),
            total_symbols,
            deduped_symbols,
            group_metadata_available: available,
        },
        groups,
    }
}
