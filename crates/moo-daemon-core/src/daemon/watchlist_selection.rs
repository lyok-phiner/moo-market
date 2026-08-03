use crate::daemon::lifecycle_config::{WatchlistBootstrapMode, WatchlistGroupSelection};
use moo::api::{
    WatchlistGroup, WatchlistGroupType, WatchlistItem, WatchlistSource, WatchlistWarning,
};

pub(super) fn derive_watchlist_source(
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

pub(super) fn is_supported_custom_watchlist_group(group: &WatchlistGroup) -> bool {
    matches!(group.group_type, WatchlistGroupType::Custom)
        && !matches!(group.name.trim(), "ALL" | "All" | "全部")
}

pub(super) fn select_groups(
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
        WatchlistBootstrapMode::CustomGroups | WatchlistBootstrapMode::CustomGroupsOnly => groups
            .iter()
            .filter(|group| is_supported_custom_watchlist_group(group))
            .cloned()
            .collect(),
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
            WatchlistGroupSelection::All => groups
                .iter()
                .filter(|group| is_supported_custom_watchlist_group(group))
                .cloned()
                .collect(),
            WatchlistGroupSelection::Names(names) => {
                let custom_map: std::collections::HashMap<&str, &WatchlistGroup> = groups
                    .iter()
                    .filter(|group| is_supported_custom_watchlist_group(group))
                    .map(|g| (g.name.as_str(), g))
                    .collect();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, group_type: WatchlistGroupType) -> WatchlistGroup {
        WatchlistGroup {
            name: name.to_string(),
            group_type,
            raw_name_hex: None,
        }
    }

    #[test]
    fn custom_selection_excludes_all_and_system_groups() {
        let groups = vec![
            group("ETF", WatchlistGroupType::Custom),
            group("ALL", WatchlistGroupType::All),
            group("All", WatchlistGroupType::System),
            group("全部", WatchlistGroupType::System),
        ];
        let mut warnings = Vec::new();
        let selected = select_groups(
            &groups,
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::CustomGroupsOnly,
            &mut warnings,
        );
        assert_eq!(
            selected.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            ["ETF"]
        );
    }

    #[test]
    fn custom_name_containing_all_is_retained() {
        let groups = vec![
            group("SmallAllStars", WatchlistGroupType::Custom),
            group("ALL", WatchlistGroupType::All),
        ];
        let mut warnings = Vec::new();
        let selected = select_groups(
            &groups,
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::CustomGroupsOnly,
            &mut warnings,
        );
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].name, "SmallAllStars");
    }
}
