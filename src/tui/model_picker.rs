//! Watchlist group-picker presentation state and projection.
//!
//! The App owns picker lifetime, selection, and mutation. This module owns only
//! the page-family display values and the pure daemon-view-to-picker projection.

use crate::WatchlistGroupsView;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPickerItem {
    pub label: String,
    pub group_name: Option<String>,
    pub is_all: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPickerState {
    pub items: Vec<GroupPickerItem>,
    pub selected_index: usize,
    pub open: bool,
    pub last_error: Option<String>,
}

pub fn build_group_picker(
    groups_view: Option<&WatchlistGroupsView>,
    error: Option<&str>,
) -> GroupPickerState {
    let mut items = Vec::new();

    // First item is always the TUI alias "All".
    items.push(GroupPickerItem {
        label: "All".to_string(),
        group_name: None,
        is_all: true,
    });

    let metadata_warning = groups_view
        .filter(|view| !view.diagnostics.group_metadata_available)
        .map(|_| "Group metadata unavailable");
    let last_error = match (error, metadata_warning) {
        (Some(existing), Some(warning)) => Some(format!("{existing}; {warning}")),
        (Some(existing), None) => Some(existing.to_string()),
        (None, Some(warning)) => Some(warning.to_string()),
        (None, None) => None,
    };

    if let Some(view) = groups_view {
        for group in &view.groups {
            // Exclude the reserved ETF group from the Watchlist UI.
            if group.name == "ETF" {
                continue;
            }
            items.push(GroupPickerItem {
                label: format!("{} ({})", group.name, group.symbol_count),
                group_name: Some(group.name.clone()),
                is_all: false,
            });
        }
    }

    GroupPickerState {
        items,
        selected_index: 0,
        open: false,
        last_error,
    }
}
