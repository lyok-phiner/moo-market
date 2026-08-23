//! Pure static-metadata mutation policy (GOV-048).
//!
//! The repository owns state, revision, persistence, health, and commit ordering.

use std::collections::{HashMap, HashSet};

use crate::daemon::{static_metadata::StaticMetadataSnapshot, watchlist_validation::security_key};
use moo::{Market, MooError, Security, WatchlistGroupType, WatchlistItem, WatchlistSecurityType};

fn watchlist_item_for(security: &Security, group_name: &str) -> WatchlistItem {
    let is_us_market = matches!(security.market, Market::Us);
    WatchlistItem {
        security: security.clone(),
        name: None,
        groups: vec![group_name.to_string()],
        security_type: WatchlistSecurityType::Equity,
        is_us_market,
        eligible_for_auto_subscribe: is_us_market,
    }
}

#[derive(Debug, Clone)]
pub enum StaticMetadataMutation {
    AddMember {
        group_name: String,
        symbols: Vec<Security>,
    },
    RemoveMember {
        group_name: String,
        symbols: Vec<Security>,
    },
    ReplaceMembers {
        group_name: String,
        symbols: Vec<Security>,
    },
    ReorderGroup {
        group_name: String,
        order: Vec<Security>,
    },
}

/// Deterministic, synchronous mutation transformation over an immutable snapshot.
pub(crate) fn apply_metadata_mutation(
    snap: &mut StaticMetadataSnapshot,
    mutation: StaticMetadataMutation,
) -> Result<(), MooError> {
    // P196A: mutation is only supported for mutable Custom groups. A System
    // group cached in the snapshot must NOT become mutable merely because it
    // is present — reject a read-only/unsupported mutation cleanly, with no
    // OpenD fallback.
    if let Some(group_name) = mutation_group_name(&mutation) {
        let is_system = snap
            .groups
            .iter()
            .any(|g| g.name == group_name && g.group_type == WatchlistGroupType::System);
        if is_system {
            return Err(MooError::UnexpectedResponse(format!(
                "system watchlist group is read-only: {group_name}"
            )));
        }
    }
    match mutation {
        StaticMetadataMutation::AddMember {
            group_name,
            symbols,
        } => {
            let entry = snap.members_by_group.get_mut(&group_name).ok_or_else(|| {
                MooError::UnexpectedResponse(format!("group not found: {group_name}"))
            })?;
            let mut existing: HashSet<String> = entry
                .securities
                .iter()
                .map(|i| security_key(&i.security))
                .collect();
            for s in symbols {
                if existing.insert(security_key(&s)) {
                    entry.securities.push(watchlist_item_for(&s, &group_name));
                }
            }
        }
        StaticMetadataMutation::RemoveMember {
            group_name,
            symbols,
        } => {
            let entry = snap.members_by_group.get_mut(&group_name).ok_or_else(|| {
                MooError::UnexpectedResponse(format!("group not found: {group_name}"))
            })?;
            let keys: HashSet<String> = symbols.iter().map(security_key).collect();
            entry
                .securities
                .retain(|i| !keys.contains(&security_key(&i.security)));
        }
        StaticMetadataMutation::ReplaceMembers {
            group_name,
            symbols,
        } => {
            let entry = snap.members_by_group.get_mut(&group_name).ok_or_else(|| {
                MooError::UnexpectedResponse(format!("group not found: {group_name}"))
            })?;
            let new_items: Vec<WatchlistItem> = symbols
                .into_iter()
                .map(|s| watchlist_item_for(&s, &group_name))
                .collect();
            entry.securities = dedupe_items(new_items);
        }
        StaticMetadataMutation::ReorderGroup { group_name, order } => {
            let entry = snap.members_by_group.get_mut(&group_name).ok_or_else(|| {
                MooError::UnexpectedResponse(format!("group not found: {group_name}"))
            })?;
            let by_key: HashMap<String, WatchlistItem> = entry
                .securities
                .iter()
                .map(|i| (security_key(&i.security), i.clone()))
                .collect();
            entry.securities = order
                .into_iter()
                .map(|s| {
                    by_key
                        .get(&security_key(&s))
                        .cloned()
                        .unwrap_or_else(|| watchlist_item_for(&s, &group_name))
                })
                .collect();
        }
    }
    Ok(())
}

fn dedupe_items(mut items: Vec<WatchlistItem>) -> Vec<WatchlistItem> {
    let mut seen = HashSet::new();
    items.retain(|i| seen.insert(security_key(&i.security)));
    items
}

fn mutation_group_name(mutation: &StaticMetadataMutation) -> Option<String> {
    match mutation {
        StaticMetadataMutation::AddMember { group_name, .. }
        | StaticMetadataMutation::RemoveMember { group_name, .. }
        | StaticMetadataMutation::ReplaceMembers { group_name, .. }
        | StaticMetadataMutation::ReorderGroup { group_name, .. } => Some(group_name.clone()),
    }
}
