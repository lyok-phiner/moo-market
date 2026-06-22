use std::collections::{BTreeMap, HashSet};

use crate::{
    api::{
        Market, Security, WatchlistGroup, WatchlistGroupType, WatchlistIgnoreReason, WatchlistItem,
        WatchlistLoadStatus, WatchlistModifyOp, WatchlistSnapshot, WatchlistSource,
        WatchlistWarning,
    },
    daemon::{DaemonWatchlistClient, WatchlistBootstrapMode, WatchlistGroupSelection},
    MooError,
};

pub(crate) async fn build_watchlist_snapshot(
    client: &dyn DaemonWatchlistClient,
    selection: &crate::daemon::WatchlistGroupSelection,
    max_groups: usize,
    mode: WatchlistBootstrapMode,
) -> Result<WatchlistSnapshot, MooError> {
    let groups = client.get_user_security_groups().await?;
    let mut warnings = Vec::new();
    let selected = select_groups(&groups, selection, max_groups, mode, &mut warnings);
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
    let source = if groups.is_empty() && items.is_empty() {
        WatchlistSource::Empty
    } else {
        WatchlistSource::OpendServer
    };
    let has_failures = warnings
        .iter()
        .any(|w| w.code == "watchlist_group_read_failed");
    let has_empty = !has_failures && items.is_empty() && !groups.is_empty();
    let load_status = if has_failures {
        WatchlistLoadStatus::Partial
    } else if groups.is_empty() && items.is_empty() {
        WatchlistLoadStatus::Empty
    } else if has_empty {
        WatchlistLoadStatus::Partial
    } else {
        WatchlistLoadStatus::Complete
    };

    Ok(WatchlistSnapshot {
        source,
        load_status,
        groups,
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

fn select_groups(
    groups: &[WatchlistGroup],
    selection: &WatchlistGroupSelection,
    max_groups: usize,
    mode: WatchlistBootstrapMode,
    warnings: &mut Vec<WatchlistWarning>,
) -> Vec<WatchlistGroup> {
    let mut selected = match mode {
        WatchlistBootstrapMode::AllGroupOnly => {
            // Only the "All" group (contains full watchlist)
            groups
                .iter()
                .filter(|g| g.name.eq_ignore_ascii_case("all"))
                .cloned()
                .collect()
        }
        WatchlistBootstrapMode::CustomGroups => {
            // Only custom groups (group_type = Custom)
            groups
                .iter()
                .filter(|g| g.group_type == WatchlistGroupType::Custom)
                .cloned()
                .collect()
        }
        WatchlistBootstrapMode::AllGroups | WatchlistBootstrapMode::SelectedGroups => {
            match selection {
                WatchlistGroupSelection::All => groups.to_vec(),
                WatchlistGroupSelection::Names(names) => groups
                    .iter()
                    .filter(|group| names.iter().any(|name| name == &group.name))
                    .cloned()
                    .collect(),
            }
        }
    };
    if selected.len() > max_groups {
        warnings.push(WatchlistWarning {
            code: "watchlist_group_limit".to_string(),
            message: format!(
                "watchlist group count {} exceeds limit {}; only first {} groups were read",
                selected.len(),
                max_groups,
                max_groups
            ),
        });
        selected.truncate(max_groups);
    }
    selected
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

fn ignore_reason(item: &WatchlistItem) -> Option<WatchlistIgnoreReason> {
    if item.security.code.trim().is_empty() {
        Some(WatchlistIgnoreReason::InvalidSecurity)
    } else if item.security.market != Market::Us {
        Some(WatchlistIgnoreReason::NonUsMarket)
    } else if !item.eligible_for_auto_subscribe {
        Some(WatchlistIgnoreReason::UnsupportedSecurityType)
    } else {
        None
    }
}

fn dedup_auto_subscribe(items: &[WatchlistItem]) -> Vec<Security> {
    let mut seen = HashSet::new();
    let mut securities = Vec::new();
    for item in items {
        if ignore_reason(item).is_none() && seen.insert(item.security.clone()) {
            securities.push(item.security.clone());
        }
    }
    securities
}

fn security_key(security: &Security) -> String {
    format!("{:?}:{}", security.market, security.code)
}
