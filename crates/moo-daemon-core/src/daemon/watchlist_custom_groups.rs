use std::{collections::HashSet, sync::Arc};

use crate::daemon::{
    static_metadata::{
        OpenDStaticMetadataRepository, StaticMetadataMutation, StaticMetadataSnapshot,
    },
    watchlist_validation::{dedup_securities, security_key, validate_custom_group},
    DaemonWatchlistClient,
};
use moo::{
    api::{
        CustomGroupMutationResult, CustomGroupMutationStatus, CustomGroupSetResult,
        CustomGroupSymbolOp, Security, WatchlistItem, WatchlistModifyOp, WatchlistWarning,
    },
    MooError,
};

/// Membership lookup from the immutable metadata snapshot (no OpenD READ).
pub(crate) async fn get_custom_group_symbols(
    snapshot: &StaticMetadataSnapshot,
    group_name: &str,
) -> Result<Vec<WatchlistItem>, MooError> {
    validate_custom_group(snapshot, group_name)?;
    snapshot
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.clone())
        .ok_or_else(|| {
            MooError::UnexpectedResponse(format!("group membership unavailable: {group_name}"))
        })
}

pub(crate) async fn add_symbols_to_custom_group(
    repo: &Arc<OpenDStaticMetadataRepository>,
    base: &StaticMetadataSnapshot,
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<CustomGroupMutationResult, MooError> {
    validate_custom_group(base, group_name)?;
    let before: Vec<WatchlistItem> = base
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.clone())
        .unwrap_or_default();
    let before_set: HashSet<String> = before.iter().map(|i| security_key(&i.security)).collect();

    let requested = dedup_securities(symbols);
    if requested.is_empty() {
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

    let already_present: Vec<Security> = requested
        .iter()
        .filter(|s| before_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let to_add: Vec<Security> = requested
        .iter()
        .filter(|s| !before_set.contains(&security_key(s)))
        .cloned()
        .collect();

    if to_add.is_empty() {
        return Ok(CustomGroupMutationResult {
            group_name: group_name.to_string(),
            operation: CustomGroupSymbolOp::Add,
            requested_symbols: requested,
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

    // Mutation WRITE.
    client
        .modify_user_security(group_name, WatchlistModifyOp::Add, to_add.clone())
        .await?;

    // Deterministic reconcile from the snapshot base (no post-write READ).
    let new_snapshot = repo
        .apply_mutation(
            base.revision,
            StaticMetadataMutation::AddMember {
                group_name: group_name.to_string(),
                symbols: to_add.clone(),
            },
        )
        .await?;
    let after: Vec<WatchlistItem> = new_snapshot
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.clone())
        .unwrap_or(before.clone());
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
        requested_symbols: requested,
        before_items: before,
        after_items: after,
        changed_symbols: changed,
        unchanged_symbols: already_present,
        missing_symbols: missing,
        status,
        warnings: Vec::new(),
    })
}

pub(crate) async fn remove_symbols_from_custom_group(
    repo: &Arc<OpenDStaticMetadataRepository>,
    base: &StaticMetadataSnapshot,
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<CustomGroupMutationResult, MooError> {
    validate_custom_group(base, group_name)?;
    let before: Vec<WatchlistItem> = base
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.clone())
        .unwrap_or_default();
    let before_set: HashSet<String> = before.iter().map(|i| security_key(&i.security)).collect();

    let requested = dedup_securities(symbols);
    if requested.is_empty() {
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

    let missing_from_before: Vec<Security> = requested
        .iter()
        .filter(|s| !before_set.contains(&security_key(s)))
        .cloned()
        .collect();
    let to_remove: Vec<Security> = requested
        .iter()
        .filter(|s| before_set.contains(&security_key(s)))
        .cloned()
        .collect();

    if to_remove.is_empty() {
        return Ok(CustomGroupMutationResult {
            group_name: group_name.to_string(),
            operation: CustomGroupSymbolOp::MoveOut,
            requested_symbols: requested,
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

    // Mutation WRITE.
    client
        .modify_user_security(group_name, WatchlistModifyOp::MoveOut, to_remove.clone())
        .await?;

    // Deterministic reconcile from the snapshot base (no post-write READ).
    let new_snapshot = repo
        .apply_mutation(
            base.revision,
            StaticMetadataMutation::RemoveMember {
                group_name: group_name.to_string(),
                symbols: to_remove.clone(),
            },
        )
        .await?;
    let after: Vec<WatchlistItem> = new_snapshot
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.clone())
        .unwrap_or_default();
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
        requested_symbols: requested,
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
    repo: &Arc<OpenDStaticMetadataRepository>,
    base: &StaticMetadataSnapshot,
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    desired_symbols: Vec<Security>,
) -> Result<CustomGroupSetResult, MooError> {
    let desired = dedup_securities(desired_symbols);
    let before: Vec<WatchlistItem> = base
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.clone())
        .unwrap_or_default();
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

    // Deterministic reconcile: the exact final membership is fully determined by
    // the WRITE responses (added / removed). Apply one ReplaceMembers mutation so
    // the repository revision advances exactly once for this logical set operation.
    let mut keep: Vec<Security> = before.iter().map(|i| i.security.clone()).collect();
    if !added.is_empty() {
        for sec in &added {
            if !keep.iter().any(|k| security_key(k) == security_key(sec)) {
                keep.push(sec.clone());
            }
        }
    }
    if !removed.is_empty() {
        let removed_keys: HashSet<String> = removed.iter().map(security_key).collect();
        keep.retain(|k| !removed_keys.contains(&security_key(k)));
    }
    let reconciled = repo
        .apply_mutation(
            base.revision,
            StaticMetadataMutation::ReplaceMembers {
                group_name: group_name.to_string(),
                symbols: keep,
            },
        )
        .await?;
    let after: Vec<WatchlistItem> = reconciled
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.clone())
        .unwrap_or_default();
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
    repo: &Arc<OpenDStaticMetadataRepository>,
    base: &StaticMetadataSnapshot,
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    desired_symbols: Vec<Security>,
) -> Result<CustomGroupSetResult, MooError> {
    validate_custom_group(base, group_name)?;
    set_custom_group_symbols_without_validation(repo, base, client, group_name, desired_symbols)
        .await
}
