//! Watchlist group-picker and chart symbol-picker presentation state and projection.
//!
//! The App owns picker lifetime, selection, and mutation. This module owns only
//! the page-family display values and the pure daemon-view-to-picker projection.

use crate::tui::chart_view::ChartSlot;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkPickerState {
    pub symbol: String,
    /// P242 — chart slot captured when the picker opened. Immutable for the
    /// picker lifetime; confirmation applies to this slot's symbol only.
    pub target_slot: crate::tui::chart_view::ChartSlot,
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
    target_slot: crate::tui::chart_view::ChartSlot,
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
        target_slot,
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

// ──────────────────────────────────────────────
// P234 — Chart symbol picker (shared for Slot A and Slot B)
// ──────────────────────────────────────────────

/// An item in the chart symbol picker (one per current-watchlist row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartSymbolPickerItem {
    /// Short display code (e.g. `AAPL`).
    pub label: String,
    /// Full authoritative security identity.
    pub security: moo::Security,
}

/// Modal state for the chart slot symbol picker.
///
/// `target_slot` is captured at open time and never changes while the picker
/// is open. Both Slot A and Slot B use this same struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartSymbolPickerState {
    pub target_slot: ChartSlot,
    pub items: Vec<ChartSymbolPickerItem>,
    pub selected_index: usize,
}

impl ChartSymbolPickerState {
    /// Build a picker for `target_slot` from the current watchlist rows.
    pub fn new(target_slot: ChartSlot, rows: &[moo::Security]) -> Self {
        let items: Vec<ChartSymbolPickerItem> = rows
            .iter()
            .map(|sec| ChartSymbolPickerItem {
                label: moo::api::helpers::format_symbol(sec),
                security: sec.clone(),
            })
            .collect();
        Self {
            target_slot,
            items,
            selected_index: 0,
        }
    }

    pub fn move_up(&mut self) {
        if !self.items.is_empty() && self.selected_index > 0 {
            self.selected_index -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if !self.items.is_empty() && self.selected_index + 1 < self.items.len() {
            self.selected_index += 1;
        }
    }

    /// The confirmed symbol, or `None` if the list is empty.
    pub fn selected_security(&self) -> Option<&moo::Security> {
        self.items
            .get(self.selected_index)
            .map(|item| &item.security)
    }

    /// Clamp `selected_index` to current items length (for watchlist mutation
    /// while the picker is open).
    pub fn clamp_to_items(&mut self) {
        if self.items.is_empty() {
            self.selected_index = 0;
        } else if self.selected_index >= self.items.len() {
            self.selected_index = self.items.len() - 1;
        }
    }
}
