use crate::WatchlistGroupsView;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WatchlistSelection {
    index: usize,
}

impl WatchlistSelection {
    pub fn index(self) -> usize {
        self.index
    }

    pub fn reset(&mut self) -> bool {
        self.move_to(0, usize::MAX)
    }

    pub fn clamp_to_len(&mut self, len: usize) -> bool {
        let max = len.saturating_sub(1);
        if len == 0 {
            self.reset()
        } else if self.index > max {
            self.move_to(max, len)
        } else {
            false
        }
    }

    pub fn move_to(&mut self, index: usize, len: usize) -> bool {
        if index >= len || self.index == index {
            return false;
        }
        self.index = index;
        true
    }

    pub fn move_previous(&mut self, len: usize) -> bool {
        if len == 0 {
            return false;
        }
        self.move_to(self.index.saturating_sub(1), len)
    }

    pub fn move_next(&mut self, len: usize) -> bool {
        if len == 0 {
            return false;
        }
        self.move_to(self.index.saturating_add(1).min(len - 1), len)
    }

    pub fn move_page_up(&mut self, step: usize, len: usize) -> bool {
        if len == 0 {
            return false;
        }
        self.move_to(self.index.saturating_sub(step), len)
    }

    pub fn move_page_down(&mut self, step: usize, len: usize) -> bool {
        if len == 0 {
            return false;
        }
        self.move_to(self.index.saturating_add(step).min(len - 1), len)
    }

    pub fn move_first(&mut self, len: usize) -> bool {
        self.move_to(0, len)
    }

    pub fn move_last(&mut self, len: usize) -> bool {
        if len == 0 {
            return false;
        }
        self.move_to(len - 1, len)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DetailScroll {
    pub offset: usize,
    pub has_focus: bool,
}

impl DetailScroll {
    pub fn scroll_down(
        &mut self,
        step: usize,
        total_rows: usize,
        visible_body_rows: usize,
    ) -> bool {
        let old = self.offset;
        let max = max_detail_scroll_offset(total_rows, visible_body_rows);
        self.offset = (self.offset + step).min(max);
        self.offset != old
    }

    pub fn scroll_up(&mut self, step: usize) -> bool {
        let old = self.offset;
        self.offset = self.offset.saturating_sub(step);
        self.offset != old
    }

    pub fn scroll_to_top(&mut self) -> bool {
        let old = self.offset;
        self.offset = 0;
        self.offset != old
    }

    pub fn scroll_to_bottom(&mut self, total_rows: usize, visible_body_rows: usize) -> bool {
        let old = self.offset;
        self.offset = max_detail_scroll_offset(total_rows, visible_body_rows);
        self.offset != old
    }

    pub fn reset(&mut self) {
        self.offset = 0;
    }
}

/// Canonical viewport-bound calculation: the maximum scroll offset such that
/// the final viewport is filled when enough rows exist.
pub fn max_detail_scroll_offset(total_data_rows: usize, visible_body_rows: usize) -> usize {
    total_data_rows.saturating_sub(visible_body_rows.max(1))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WatchlistFocus {
    #[default]
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainPanelFocus {
    #[default]
    Watchlist,
    Industry,
    PeriodRank,
    DetailPanel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TuiPage {
    #[default]
    Dashboard,
    IndustryDetail,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IndustryDetailLoadState {
    Loading,
    Loaded(crate::api::IndustryDetailResult),
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndustryDetailPageState {
    pub industry_code: String,
    pub industry_name: String,
    pub load_state: IndustryDetailLoadState,
    pub request_generation: u64,
    pub origin_focus: MainPanelFocus,
    pub origin_selected_code: Option<String>,
    pub origin_logical_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WatchlistContext {
    active_focus: WatchlistFocus,
    primary_selection: WatchlistSelection,
    secondary_selection: WatchlistSelection,
}

impl WatchlistContext {
    pub fn active_focus(self) -> WatchlistFocus {
        self.active_focus
    }

    pub fn set_active_focus(&mut self, focus: WatchlistFocus) -> bool {
        if self.active_focus == focus {
            return false;
        }
        self.active_focus = focus;
        true
    }

    pub fn toggle_active_focus(&mut self) -> bool {
        let next = match self.active_focus {
            WatchlistFocus::Primary => WatchlistFocus::Secondary,
            WatchlistFocus::Secondary => WatchlistFocus::Primary,
        };
        self.set_active_focus(next)
    }

    pub fn selected_index(self) -> usize {
        self.selection_for(self.active_focus).index()
    }

    pub fn selected_index_for(self, focus: WatchlistFocus) -> usize {
        self.selection_for(focus).index()
    }

    pub fn reset_selection_for(&mut self, focus: WatchlistFocus) -> bool {
        self.selection_for_mut(focus).reset()
    }

    pub fn clamp_selection_for_to_len(&mut self, focus: WatchlistFocus, len: usize) -> bool {
        self.selection_for_mut(focus).clamp_to_len(len)
    }

    pub fn reset_active_selection(&mut self) -> bool {
        self.active_selection_mut().reset()
    }

    pub fn clamp_active_selection_to_len(&mut self, len: usize) -> bool {
        self.active_selection_mut().clamp_to_len(len)
    }

    pub fn move_active_previous(&mut self, len: usize) -> bool {
        self.active_selection_mut().move_previous(len)
    }

    pub fn move_active_next(&mut self, len: usize) -> bool {
        self.active_selection_mut().move_next(len)
    }

    pub fn move_active_page_up(&mut self, step: usize, len: usize) -> bool {
        self.active_selection_mut().move_page_up(step, len)
    }

    pub fn move_active_page_down(&mut self, step: usize, len: usize) -> bool {
        self.active_selection_mut().move_page_down(step, len)
    }

    pub fn move_active_first(&mut self, len: usize) -> bool {
        self.active_selection_mut().move_first(len)
    }

    pub fn move_active_last(&mut self, len: usize) -> bool {
        self.active_selection_mut().move_last(len)
    }
    pub fn move_active_to(&mut self, index: usize, len: usize) -> bool {
        self.active_selection_mut().move_to(index, len)
    }

    fn selection_for(self, focus: WatchlistFocus) -> WatchlistSelection {
        match focus {
            WatchlistFocus::Primary => self.primary_selection,
            WatchlistFocus::Secondary => self.secondary_selection,
        }
    }

    fn selection_for_mut(&mut self, focus: WatchlistFocus) -> &mut WatchlistSelection {
        match focus {
            WatchlistFocus::Primary => &mut self.primary_selection,
            WatchlistFocus::Secondary => &mut self.secondary_selection,
        }
    }

    fn active_selection_mut(&mut self) -> &mut WatchlistSelection {
        self.selection_for_mut(self.active_focus)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveRowState {
    Pending,
    Live,
    Unavailable,
    Error,
}

impl LiveRowState {
    pub fn as_str(self) -> &'static str {
        match self {
            LiveRowState::Pending => "pending",
            LiveRowState::Live => "live",
            LiveRowState::Unavailable => "unavailable",
            LiveRowState::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchlistTableRow {
    pub security: crate::Security,
    pub symbol: String,
    pub last: String,
    pub change: String,
    pub change_rate: String,
    pub snapshot_source: String,
    pub min3: String,
    pub min15: String,
    pub min60: String,
    pub errors: String,
    pub live_state: LiveRowState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataState {
    Ok,
    Partial,
    Empty,
    Error,
}

impl DataState {
    pub fn as_str(self) -> &'static str {
        match self {
            DataState::Ok => "ok",
            DataState::Partial => "partial",
            DataState::Empty => "empty",
            DataState::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandleDetailRow {
    pub period: String,
    pub bars: String,
    pub status: String,
    pub latest_time: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSymbolDetail {
    pub security: crate::Security,
    pub symbol: String,
    pub name: String,
    pub snapshot: String,
    pub snapshot_source: String,
    pub last: String,
    pub change: String,
    pub change_rate: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub prev_close: String,
    pub volume: String,
    pub turnover: String,
    pub turnover_rate: String,
    pub amplitude: String,
    pub updated_at: String,
    pub candles: Vec<CandleDetailRow>,
    pub errors: Vec<String>,
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSummary {
    pub connection: String,
    pub subscription_count: String,
    pub subscriber_count: String,
    pub startup_feed: String,
    pub last_refresh: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuiSecondaryFeedDetail {
    pub symbol: String,
    pub order_book_bids: usize,
    pub order_book_asks: usize,
    pub order_book_status: String,
    pub ticker_items: usize,
    pub ticker_status: String,
    pub timeline_items: usize,
    pub timeline_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedViewModel {
    pub membership_generation: Option<u64>,
    pub rows: Vec<WatchlistTableRow>,
    pub details: Vec<SelectedSymbolDetail>,
    pub status: StatusSummary,
    pub data_state: DataState,
    pub empty_message: Option<String>,
}

impl LoadedViewModel {
    pub fn selected_detail(&self, index: usize) -> Option<&SelectedSymbolDetail> {
        self.details.get(index)
    }
}

pub fn build_group_picker(
    groups_view: Option<&WatchlistGroupsView>,
    error: Option<&str>,
) -> GroupPickerState {
    let mut items = Vec::new();

    // First item is always the TUI alias "All"
    items.push(GroupPickerItem {
        label: "All".to_string(),
        group_name: None,
        is_all: true,
    });

    let mut last_error = error.map(|s| s.to_string());

    if let Some(view) = groups_view {
        // Check for metadata-unavailable diagnostic
        if !view.diagnostics.group_metadata_available {
            let warning = "Group metadata unavailable".to_string();
            last_error = Some(match last_error {
                Some(existing) => format!("{existing}; {warning}"),
                None => warning,
            });
        }

        for group in &view.groups {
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
