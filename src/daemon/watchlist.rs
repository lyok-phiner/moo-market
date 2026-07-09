use std::collections::BTreeMap;

use crate::{
    api::{
        Security, WatchlistGroup, WatchlistGroupTypeFilter, WatchlistItem, WatchlistLoadStatus,
        WatchlistModifyOp, WatchlistSnapshot, WatchlistWarning,
    },
    daemon::{
        lifecycle_config::WatchlistBootstrapMode,
        watchlist_ignore::{dedup_auto_subscribe, ignore_reason},
        watchlist_selection::{derive_watchlist_source, select_groups},
        watchlist_validation::security_key,
        DaemonWatchlistClient,
    },
    MooError,
};

pub use super::watchlist_cache::CustomGroupCache;

#[cfg(test)]
use crate::api::WatchlistGroupType;

pub(crate) async fn build_watchlist_snapshot(
    client: &dyn DaemonWatchlistClient,
    selection: &crate::daemon::WatchlistGroupSelection,
    max_groups: usize,
    mode: WatchlistBootstrapMode,
) -> Result<WatchlistSnapshot, MooError> {
    let groups = load_groups_for_mode(client, &mode).await?;
    let mut warnings = Vec::new();
    let selected = select_groups(&groups, selection, max_groups, mode.clone(), &mut warnings);
    let mut by_security = BTreeMap::<String, WatchlistItem>::new();

    for group in &selected {
        match client.get_user_securities(&group.name).await {
            Ok(items) => merge_items(&mut by_security, group, items),
            Err(err) => warnings.push(WatchlistWarning {
                code: "watchlist_group_read_failed".to_string(),
                message: format!("failed to read watchlist group {}: {err}", group.name),
            }),
        }
    }

    if selected.is_empty()
        && matches!(
            mode,
            WatchlistBootstrapMode::CustomGroups
                | WatchlistBootstrapMode::CustomGroupsOnly
                | WatchlistBootstrapMode::SelectedCustomGroups
        )
    {
        warnings.push(WatchlistWarning {
            code: "no_custom_groups_found".to_string(),
            message: "no custom groups found".to_string(),
        });
    }

    let items = by_security.into_values().collect::<Vec<_>>();
    let ignored_for_subscription = items
        .iter()
        .filter_map(|item| ignore_reason(item).map(|reason| (item, reason)))
        .map(|(item, reason)| crate::api::IgnoredWatchlistItem {
            item: item.clone(),
            reason,
        })
        .collect::<Vec<_>>();
    let subscribed_from_watchlist = dedup_auto_subscribe(&items);
    let source = derive_watchlist_source(&mode, &selected, &items);
    let has_failures = warnings
        .iter()
        .any(|w| w.code == "watchlist_group_read_failed");
    let load_status = if has_failures {
        WatchlistLoadStatus::Partial
    } else if selected.is_empty() && items.is_empty() {
        WatchlistLoadStatus::Empty
    } else {
        WatchlistLoadStatus::Complete
    };

    Ok(WatchlistSnapshot {
        source,
        load_status,
        groups: selected,
        items,
        ignored_for_subscription,
        subscribed_from_watchlist,
        warnings,
    })
}

pub(crate) async fn modify_watchlist(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    op: WatchlistModifyOp,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    client
        .modify_user_security(group_name, op, securities)
        .await
}

async fn load_groups_for_mode(
    client: &dyn DaemonWatchlistClient,
    mode: &WatchlistBootstrapMode,
) -> Result<Vec<WatchlistGroup>, MooError> {
    match mode {
        WatchlistBootstrapMode::CustomGroups
        | WatchlistBootstrapMode::CustomGroupsOnly
        | WatchlistBootstrapMode::SelectedCustomGroups => {
            client
                .get_user_security_groups_by_type(WatchlistGroupTypeFilter::Custom)
                .await
        }
        WatchlistBootstrapMode::AllGroupOnly
        | WatchlistBootstrapMode::SelectedGroups
        | WatchlistBootstrapMode::AllGroups => client.get_user_security_groups().await,
        WatchlistBootstrapMode::None => Ok(Vec::new()),
    }
}

fn merge_items(
    by_security: &mut BTreeMap<String, WatchlistItem>,
    group: &WatchlistGroup,
    items: Vec<WatchlistItem>,
) {
    for mut item in items {
        item.groups = vec![group.name.clone()];
        let key = security_key(&item.security);
        if let Some(existing) = by_security.get_mut(&key) {
            if !existing.groups.iter().any(|name| name == &group.name) {
                existing.groups.push(group.name.clone());
                existing.groups.sort();
            }
        } else {
            by_security.insert(key, item);
        }
    }
}

#[cfg(test)]
#[path = "watchlist_tests.rs"]
mod watchlist_tests;
