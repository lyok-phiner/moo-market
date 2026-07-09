use crate::{
    api::{WatchlistGroup, WatchlistItem, WatchlistSource, WatchlistWarning},
    daemon::lifecycle_config::{WatchlistBootstrapMode, WatchlistGroupSelection},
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
