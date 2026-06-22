use std::{
    collections::{BTreeMap, HashSet},
    time::Instant,
};

use crate::{
    api::{
        CustomGroupMutationResult, CustomGroupMutationStatus, CustomGroupSetResult,
        CustomGroupSymbolOp, Market, Security, WatchlistGroup, WatchlistGroupType,
        WatchlistGroupTypeFilter, WatchlistIgnoreReason, WatchlistItem, WatchlistLoadStatus,
        WatchlistModifyOp, WatchlistSnapshot, WatchlistSource, WatchlistWarning,
    },
    daemon::{DaemonWatchlistClient, WatchlistBootstrapMode, WatchlistGroupSelection},
    MooError,
};

/// TTL cache for custom group list (GetUserSecurityGroup Custom=1 result).
pub struct CustomGroupCache {
    groups: Vec<WatchlistGroup>,
    loaded_at: Instant,
}

impl CustomGroupCache {
    pub fn new(groups: Vec<WatchlistGroup>) -> Self {
        Self {
            groups,
            loaded_at: Instant::now(),
        }
    }

    pub fn groups(&self) -> &[WatchlistGroup] {
        &self.groups
    }

    pub fn is_fresh(&self, ttl: std::time::Duration) -> bool {
        self.loaded_at.elapsed() < ttl
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
}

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

/// Validate that a named group exists and is a Custom group.
pub(crate) async fn validate_custom_group(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
) -> Result<WatchlistGroup, MooError> {
    let groups = client
        .get_user_security_groups_by_type(WatchlistGroupTypeFilter::Custom)
        .await?;
    groups
        .iter()
        .find(|g| g.name == group_name)
        .cloned()
        .ok_or_else(|| {
            MooError::UnexpectedResponse(format!("custom group not found: {group_name}"))
        })
        .and_then(|g| {
            if g.group_type != WatchlistGroupType::Custom {
                Err(MooError::UnexpectedResponse(format!(
                    "watchlist group is not custom: {}",
                    g.name
                )))
            } else {
                Ok(g)
            }
        })
}

fn dedup_securities(securities: Vec<Security>) -> Vec<Security> {
    let mut seen = HashSet::new();
    securities
        .into_iter()
        .filter(|s| seen.insert(s.clone()))
        .collect()
}

fn security_key(security: &Security) -> String {
    format!("{:?}:{}", security.market, security.code)
}

pub(crate) async fn list_custom_groups(
    client: &dyn DaemonWatchlistClient,
) -> Result<Vec<WatchlistGroup>, MooError> {
    client
        .get_user_security_groups_by_type(WatchlistGroupTypeFilter::Custom)
        .await
}

pub(crate) async fn get_custom_group_symbols(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
) -> Result<Vec<WatchlistItem>, MooError> {
    validate_custom_group(client, group_name).await?;
    client.get_user_securities(group_name).await
}

pub(crate) async fn add_symbols_to_custom_group(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<CustomGroupMutationResult, MooError> {
    validate_custom_group(client, group_name).await?;
    let deduped = dedup_securities(symbols);
    let before = client.get_user_securities(group_name).await?;
    let before_set: HashSet<String> = before.iter().map(|i| security_key(&i.security)).collect();

    if deduped.is_empty() {
        return Ok(CustomGroupMutationResult {
            group_name: group_name.to_string(),
            operation: CustomGroupSymbolOp::Add,
            requested_symbols: Vec::new(),
            before_items: before.clone(),
            after_items: before,
            changed_symbols: Vec::new(),
            unchanged_symbols: Vec::new(),
            missing_symbols: Vec::new(),
            status: CustomGroupMutationStatus::NoOp,
            warnings: vec![WatchlistWarning {
                code: "empty_symbols".to_string(),
                message: "no symbols to add".to_string(),
            }],
        });
    }

    let already_present: Vec<Security> = deduped
        .iter()
        .filter(|s| before_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let to_add: Vec<Security> = deduped
        .iter()
        .filter(|s| !before_set.contains(&security_key(s)))
        .cloned()
        .collect();

    if to_add.is_empty() {
        return Ok(CustomGroupMutationResult {
            group_name: group_name.to_string(),
            operation: CustomGroupSymbolOp::Add,
            requested_symbols: deduped,
            before_items: before.clone(),
            after_items: before,
            changed_symbols: Vec::new(),
            unchanged_symbols: already_present,
            missing_symbols: Vec::new(),
            status: CustomGroupMutationStatus::NoOp,
            warnings: vec![WatchlistWarning {
                code: "all_already_present".to_string(),
                message: "all requested symbols already in group".to_string(),
            }],
        });
    }

    client
        .modify_user_security(group_name, WatchlistModifyOp::Add, to_add.clone())
        .await?;
    let after = client.get_user_securities(group_name).await?;
    let after_set: HashSet<String> = after.iter().map(|i| security_key(&i.security)).collect();
    let changed: Vec<Security> = to_add
        .iter()
        .filter(|s| after_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let missing: Vec<Security> = to_add
        .iter()
        .filter(|s| !after_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let unchanged: Vec<Security> = deduped
        .iter()
        .filter(|s| before_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let status = if missing.is_empty() {
        CustomGroupMutationStatus::Complete
    } else if changed.is_empty() {
        CustomGroupMutationStatus::Failed
    } else {
        CustomGroupMutationStatus::PartialFailure
    };

    Ok(CustomGroupMutationResult {
        group_name: group_name.to_string(),
        operation: CustomGroupSymbolOp::Add,
        requested_symbols: deduped,
        before_items: before,
        after_items: after,
        changed_symbols: changed,
        unchanged_symbols: unchanged,
        missing_symbols: missing,
        status,
        warnings: Vec::new(),
    })
}

pub(crate) async fn remove_symbols_from_custom_group(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<CustomGroupMutationResult, MooError> {
    validate_custom_group(client, group_name).await?;
    let deduped = dedup_securities(symbols);
    let before = client.get_user_securities(group_name).await?;
    let before_set: HashSet<String> = before.iter().map(|i| security_key(&i.security)).collect();

    if deduped.is_empty() {
        return Ok(CustomGroupMutationResult {
            group_name: group_name.to_string(),
            operation: CustomGroupSymbolOp::MoveOut,
            requested_symbols: Vec::new(),
            before_items: before.clone(),
            after_items: before,
            changed_symbols: Vec::new(),
            unchanged_symbols: Vec::new(),
            missing_symbols: Vec::new(),
            status: CustomGroupMutationStatus::NoOp,
            warnings: vec![WatchlistWarning {
                code: "empty_symbols".to_string(),
                message: "no symbols to remove".to_string(),
            }],
        });
    }

    let missing_from_before: Vec<Security> = deduped
        .iter()
        .filter(|s| !before_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let to_remove: Vec<Security> = deduped
        .iter()
        .filter(|s| before_set.contains(&security_key(s)))
        .cloned()
        .collect();

    if to_remove.is_empty() {
        return Ok(CustomGroupMutationResult {
            group_name: group_name.to_string(),
            operation: CustomGroupSymbolOp::MoveOut,
            requested_symbols: deduped,
            before_items: before.clone(),
            after_items: before,
            changed_symbols: Vec::new(),
            unchanged_symbols: missing_from_before,
            missing_symbols: Vec::new(),
            status: CustomGroupMutationStatus::NoOp,
            warnings: vec![WatchlistWarning {
                code: "none_to_remove".to_string(),
                message: "none of the requested symbols are present in group".to_string(),
            }],
        });
    }

    client
        .modify_user_security(group_name, WatchlistModifyOp::MoveOut, to_remove.clone())
        .await?;
    let after = client.get_user_securities(group_name).await?;
    let after_set: HashSet<String> = after.iter().map(|i| security_key(&i.security)).collect();
    let removed: Vec<Security> = to_remove
        .iter()
        .filter(|s| !after_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let still_present: Vec<Security> = to_remove
        .iter()
        .filter(|s| after_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let status = if still_present.is_empty() {
        CustomGroupMutationStatus::Complete
    } else if removed.is_empty() {
        CustomGroupMutationStatus::Failed
    } else {
        CustomGroupMutationStatus::PartialFailure
    };

    Ok(CustomGroupMutationResult {
        group_name: group_name.to_string(),
        operation: CustomGroupSymbolOp::MoveOut,
        requested_symbols: deduped,
        before_items: before,
        after_items: after,
        changed_symbols: removed,
        unchanged_symbols: missing_from_before,
        missing_symbols: still_present,
        status,
        warnings: Vec::new(),
    })
}

pub(crate) async fn set_custom_group_symbols_without_validation(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    desired_symbols: Vec<Security>,
) -> Result<CustomGroupSetResult, MooError> {
    let desired = dedup_securities(desired_symbols);
    let before = client.get_user_securities(group_name).await?;
    let before_set: HashSet<String> = before.iter().map(|i| security_key(&i.security)).collect();
    let desired_set: HashSet<String> = desired.iter().map(security_key).collect();

    let to_add: Vec<Security> = desired
        .iter()
        .filter(|s| !before_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let to_remove: Vec<Security> = before
        .iter()
        .filter(|i| !desired_set.contains(&security_key(&i.security)))
        .map(|i| i.security.clone())
        .collect();

    let mut added: Vec<Security> = Vec::new();
    let mut removed: Vec<Security> = Vec::new();
    let mut warnings: Vec<WatchlistWarning> = Vec::new();

    if !to_add.is_empty() {
        match client
            .modify_user_security(group_name, WatchlistModifyOp::Add, to_add.clone())
            .await
        {
            Ok(()) => added = to_add.clone(),
            Err(e) => warnings.push(WatchlistWarning {
                code: "add_failed".to_string(),
                message: format!("failed to add symbols to {group_name}: {e}"),
            }),
        }
    }
    if !to_remove.is_empty() {
        match client
            .modify_user_security(group_name, WatchlistModifyOp::MoveOut, to_remove.clone())
            .await
        {
            Ok(()) => removed = to_remove.clone(),
            Err(e) => warnings.push(WatchlistWarning {
                code: "remove_failed".to_string(),
                message: format!("failed to remove symbols from {group_name}: {e}"),
            }),
        }
    }

    let after = client.get_user_securities(group_name).await?;
    let after_set: HashSet<String> = after.iter().map(|i| security_key(&i.security)).collect();
    let missing_after_set: Vec<Security> = desired
        .iter()
        .filter(|s| !after_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let unexpected_after_set: Vec<Security> = after
        .iter()
        .filter(|i| !desired_set.contains(&security_key(&i.security)))
        .map(|i| i.security.clone())
        .collect();
    let status = if missing_after_set.is_empty() && unexpected_after_set.is_empty() {
        CustomGroupMutationStatus::Complete
    } else if added.is_empty() && removed.is_empty() && !to_add.is_empty() && !to_remove.is_empty()
    {
        CustomGroupMutationStatus::Failed
    } else {
        CustomGroupMutationStatus::PartialFailure
    };

    Ok(CustomGroupSetResult {
        group_name: group_name.to_string(),
        desired_symbols: desired,
        before_items: before,
        after_items: after,
        to_add,
        to_remove,
        added,
        removed,
        missing_after_set,
        unexpected_after_set,
        status,
        warnings,
    })
}

#[allow(dead_code)]
pub(crate) async fn set_custom_group_symbols(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    desired_symbols: Vec<Security>,
) -> Result<CustomGroupSetResult, MooError> {
    validate_custom_group(client, group_name).await?;
    set_custom_group_symbols_without_validation(client, group_name, desired_symbols).await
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

fn derive_watchlist_source(
    mode: &WatchlistBootstrapMode,
    selected: &[WatchlistGroup],
    items: &[WatchlistItem],
) -> WatchlistSource {
    if selected.is_empty() && items.is_empty() {
        return WatchlistSource::Empty;
    }
    match mode {
        WatchlistBootstrapMode::CustomGroups | WatchlistBootstrapMode::CustomGroupsOnly => {
            WatchlistSource::CustomGroupsOnly
        }
        WatchlistBootstrapMode::SelectedCustomGroups => WatchlistSource::SelectedCustomGroups,
        WatchlistBootstrapMode::AllGroupOnly => WatchlistSource::AllGroupOnly,
        WatchlistBootstrapMode::SelectedGroups => WatchlistSource::SelectedGroups,
        WatchlistBootstrapMode::AllGroups => WatchlistSource::AllGroups,
        WatchlistBootstrapMode::None => WatchlistSource::None,
    }
}

fn select_groups(
    groups: &[WatchlistGroup],
    selection: &WatchlistGroupSelection,
    max_groups: usize,
    mode: WatchlistBootstrapMode,
    warnings: &mut Vec<WatchlistWarning>,
) -> Vec<WatchlistGroup> {
    let mut selected = match mode {
        WatchlistBootstrapMode::AllGroupOnly => groups
            .iter()
            .filter(|g| g.name.eq_ignore_ascii_case("all"))
            .cloned()
            .collect(),
        WatchlistBootstrapMode::CustomGroups | WatchlistBootstrapMode::CustomGroupsOnly => {
            groups.to_vec()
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
        WatchlistBootstrapMode::SelectedCustomGroups => match selection {
            WatchlistGroupSelection::All => groups.to_vec(),
            WatchlistGroupSelection::Names(names) => {
                let custom_map: std::collections::HashMap<&str, &WatchlistGroup> =
                    groups.iter().map(|g| (g.name.as_str(), g)).collect();
                let mut result = Vec::new();
                for name in names {
                    match custom_map.get(name.as_str()) {
                        Some(g) => result.push((*g).clone()),
                        None => warnings.push(WatchlistWarning {
                            code: "custom_group_not_found".to_string(),
                            message: format!(
                                "custom group not found: {name}; not falling back to system groups"
                            ),
                        }),
                    }
                }
                result
            }
        },
        WatchlistBootstrapMode::None => Vec::new(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opend::is_opend_rate_limit_error;
    use std::time::Duration;

    #[test]
    fn test_custom_group_cache_is_fresh() {
        let cache = CustomGroupCache::new(vec![]);
        assert!(cache.is_fresh(Duration::from_secs(3600)));
    }

    #[test]
    fn test_custom_group_cache_is_not_fresh() {
        let cache = CustomGroupCache::new(vec![]);
        assert!(!cache.is_fresh(Duration::from_nanos(1)));
    }

    #[test]
    fn test_custom_group_cache_groups() {
        let groups = vec![WatchlistGroup {
            name: "test".to_string(),
            group_type: WatchlistGroupType::Custom,
            raw_name_hex: None,
        }];
        let cache = CustomGroupCache::new(groups.clone());
        assert_eq!(cache.groups(), &groups);
    }

    #[test]
    fn test_custom_group_cache_is_empty() {
        let cache = CustomGroupCache::new(vec![]);
        assert!(cache.is_empty());
    }

    #[test]
    fn test_custom_group_cache_not_empty() {
        let cache = CustomGroupCache::new(vec![WatchlistGroup {
            name: "test".to_string(),
            group_type: WatchlistGroupType::Custom,
            raw_name_hex: None,
        }]);
        assert!(!cache.is_empty());
    }

    #[test]
    fn test_is_opend_rate_limit_error_high_frequency() {
        let err = MooError::Internal(
            "Get Watchlist Groups request failed due to high frequency".to_string(),
        );
        assert!(is_opend_rate_limit_error(&err));
    }

    #[test]
    fn test_is_opend_rate_limit_error_too_frequent() {
        let err = MooError::Internal("request too frequent, try again later".to_string());
        assert!(is_opend_rate_limit_error(&err));
    }

    #[test]
    fn test_is_opend_rate_limit_error_case_insensitive() {
        let err = MooError::Internal("High Frequency request".to_string());
        assert!(is_opend_rate_limit_error(&err));
    }

    #[test]
    fn test_is_opend_rate_limit_error_other_error() {
        let err = MooError::Internal("some other error".to_string());
        assert!(!is_opend_rate_limit_error(&err));
    }

    #[test]
    fn test_is_opend_rate_limit_error_timeout() {
        let err = MooError::Timeout;
        assert!(!is_opend_rate_limit_error(&err));
    }

    #[test]
    fn test_is_opend_rate_limit_error_too_many_requests() {
        let err = MooError::Internal("too many requests from opend".to_string());
        assert!(is_opend_rate_limit_error(&err));
    }
}
