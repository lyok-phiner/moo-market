use std::collections::BTreeMap;

use crate::daemon::{
    lifecycle_config::WatchlistBootstrapMode,
    static_metadata::StaticMetadataSnapshot,
    watchlist_ignore::{dedup_auto_subscribe, ignore_reason},
    watchlist_selection::{derive_watchlist_source, select_groups},
    watchlist_validation::security_key,
    DaemonWatchlistClient,
};
use moo::{
    api::{
        Security, WatchlistGroup, WatchlistItem, WatchlistLoadStatus, WatchlistModifyOp,
        WatchlistSnapshot, WatchlistWarning,
    },
    MooError,
};

pub use super::watchlist_cache::CustomGroupCache;

#[cfg(test)]
use moo::api::WatchlistGroupType;

/// Pure builder: derives the watchlist snapshot from an already-acquired
/// Repository metadata snapshot. No OpenD I/O, no Repository I/O, no client.
pub(crate) fn build_watchlist_snapshot(
    snapshot: &StaticMetadataSnapshot,
    selection: &crate::daemon::WatchlistGroupSelection,
    max_groups: usize,
    mode: WatchlistBootstrapMode,
) -> Result<WatchlistSnapshot, MooError> {
    let groups = snapshot.groups.clone();
    let mut warnings = Vec::new();
    let selected = select_groups(&groups, selection, max_groups, mode.clone(), &mut warnings);
    let mut by_security = BTreeMap::<String, WatchlistItem>::new();

    for group in &selected {
        if let Some(entry) = snapshot.members_by_group.get(&group.name) {
            merge_items(&mut by_security, group, entry.securities.clone());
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
        .map(|(item, reason)| moo::api::IgnoredWatchlistItem {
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

#[cfg(test)]
mod b_tests {
    use super::*;
    use crate::daemon::{
        lifecycle_config::WatchlistBootstrapMode,
        static_metadata::{
            StaticMetadataScope, StaticMetadataSnapshot, StaticMetadataSource,
            STATIC_METADATA_SCHEMA_VERSION,
        },
        WatchlistGroupSelection,
    };
    use moo::api::{GetWatchlistSecuritiesResult, WatchlistGroupType, WatchlistSecurityType};
    use std::collections::HashMap;

    fn group(name: &str) -> WatchlistGroup {
        WatchlistGroup {
            name: name.into(),
            group_type: WatchlistGroupType::Custom,
            raw_name_hex: None,
        }
    }
    fn item(code: &str) -> WatchlistItem {
        WatchlistItem {
            security: moo::Security::new(moo::Market::Us, code),
            name: None,
            groups: vec![],
            security_type: WatchlistSecurityType::Equity,
            is_us_market: true,
            eligible_for_auto_subscribe: true,
        }
    }
    fn snapshot(
        groups: Vec<WatchlistGroup>,
        members: Vec<(&str, Vec<WatchlistItem>)>,
    ) -> StaticMetadataSnapshot {
        let mut members_by_group: HashMap<String, GetWatchlistSecuritiesResult> = HashMap::new();
        for (g, items) in members {
            members_by_group.insert(
                g.to_string(),
                GetWatchlistSecuritiesResult {
                    group_name: moo::WatchlistGroupName::new(g).unwrap(),
                    securities: items,
                },
            );
        }
        StaticMetadataSnapshot {
            schema_version: STATIC_METADATA_SCHEMA_VERSION,
            scope: StaticMetadataScope::default_profile(),
            revision: 1,
            created_at: "0".into(),
            refreshed_at: "0".into(),
            source: StaticMetadataSource::OpenDBootstrap,
            groups,
            members_by_group,
        }
    }

    // B1 — pure builder produces expected groups/symbols with no client.
    #[test]
    fn b1_pure_builder_produces_expected_view() {
        let snap = snapshot(
            vec![group("G1"), group("G2")],
            vec![("G1", vec![item("A"), item("B")]), ("G2", vec![item("C")])],
        );
        let view = build_watchlist_snapshot(
            &snap,
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::CustomGroupsOnly,
        )
        .unwrap();
        assert_eq!(view.groups.len(), 2);
        assert_eq!(view.items.len(), 3);
        assert_eq!(view.load_status, moo::WatchlistLoadStatus::Complete);
    }

    // B2 — configured group with zero members stays an empty group.
    #[test]
    fn b2_empty_group_preserved() {
        let snap = snapshot(vec![group("G1")], vec![("G1", vec![])]);
        let view = build_watchlist_snapshot(
            &snap,
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::CustomGroupsOnly,
        )
        .unwrap();
        assert_eq!(view.groups.len(), 1);
        assert_eq!(view.groups[0].name, "G1");
        assert_eq!(view.items.len(), 0);
        assert_eq!(view.load_status, moo::WatchlistLoadStatus::Complete);
    }

    // B3 — missing/absent groups yield an empty result, no fallback read.
    #[test]
    fn b3_absent_group_empty_no_fallback() {
        let snap = snapshot(vec![], vec![]);
        let view = build_watchlist_snapshot(
            &snap,
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::CustomGroupsOnly,
        )
        .unwrap();
        assert_eq!(view.groups.len(), 0);
        assert_eq!(view.items.len(), 0);
        assert_eq!(view.load_status, moo::WatchlistLoadStatus::Empty);
        assert!(view
            .warnings
            .iter()
            .any(|w| w.code == "no_custom_groups_found"));
    }

    // B4 — overlapping memberships are merged/deduped preserving ordering.
    #[test]
    fn b4_multiple_groups_dedup_and_ordering() {
        let snap = snapshot(
            vec![group("G1"), group("G2")],
            vec![
                ("G1", vec![item("A"), item("B")]),
                ("G2", vec![item("B"), item("C")]),
            ],
        );
        let view = build_watchlist_snapshot(
            &snap,
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::CustomGroupsOnly,
        )
        .unwrap();
        let codes: Vec<String> = view.items.iter().map(|i| i.security.code.clone()).collect();
        // BTreeMap keyed by security key -> A, B, C already present; B kept once.
        assert_eq!(
            codes,
            vec!["A".to_string(), "B".to_string(), "C".to_string()]
        );
        assert_eq!(view.items.len(), 3);
    }
}
