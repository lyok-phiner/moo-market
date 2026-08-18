//! Watchlist group-picker presentation state and projection.
//!
//! The App owns picker lifetime, selection, and mutation. This module owns only
//! the page-family display values and the pure daemon-view-to-picker projection.

use moo::WatchlistGroupsView;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPickerItem {
    pub label: String,
    pub group_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkPickerItem {
    pub label: String,
    pub benchmark: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BenchmarkPickerState {
    pub symbol: String,
    pub effective: String,
    pub source: String,
    pub default_benchmark: String,
    pub items: Vec<BenchmarkPickerItem>,
    pub selected_index: usize,
    pub open: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPickerState {
    pub items: Vec<GroupPickerItem>,
    pub selected_index: usize,
    pub open: bool,
    pub last_error: Option<String>,
}

pub fn build_benchmark_picker(
    symbol: &str,
    active: &str,
    default_benchmark: &str,
) -> BenchmarkPickerState {
    let mut items = vec![BenchmarkPickerItem {
        label: format!("Use default ({default_benchmark})"),
        benchmark: default_benchmark.to_string(),
    }];
    items.extend(
        moo_domain::BenchmarkId::candidates()
            .into_iter()
            .map(|id| BenchmarkPickerItem {
                label: id.as_str().to_string(),
                benchmark: id.as_str().to_string(),
            }),
    );
    let selected_index = if active == default_benchmark {
        0
    } else {
        items
            .iter()
            .position(|item| item.benchmark == active)
            .unwrap_or(0)
    };
    BenchmarkPickerState {
        symbol: symbol.to_string(),
        effective: active.to_string(),
        source: if active == default_benchmark {
            "default".into()
        } else {
            "symbol override".into()
        },
        default_benchmark: default_benchmark.to_string(),
        items,
        selected_index,
        open: true,
        last_error: None,
    }
}

pub fn build_group_picker(
    groups_view: Option<&WatchlistGroupsView>,
    error: Option<&str>,
) -> GroupPickerState {
    let mut items = Vec::new();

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
                group_name: group.name.clone(),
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
