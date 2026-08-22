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
pub enum VisibleWatchlistFocus {
    Groups,
    #[default]
    Symbols,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainPanelFocus {
    #[default]
    Watchlist,
    Industry,
    EtfBenchmark,
    /// P234 — chart area focus: the user can select Slot A/B and open the
    /// symbol picker.
    ChartArea,
    DetailPanel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TuiPage {
    #[default]
    Dashboard,

    StockDetail,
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
