use std::time::Instant;

use super::App;
use crate::tui::input::Action;

impl App {
    pub fn apply(&mut self, action: Action) -> bool {
        match action {
            Action::Quit => true,
            Action::Reload => {
                self.reload();
                false
            }
            Action::ToggleStatus => {
                self.show_status = !self.show_status;
                false
            }
            Action::MoveUp => {
                if self.picker_open() {
                    self.move_picker_up();
                } else if self.watchlist_context.move_active_previous(self.rows_len()) {
                    self.clear_secondary_feeds();
                }
                false
            }
            Action::MoveDown => {
                if self.picker_open() {
                    self.move_picker_down();
                } else if self.watchlist_context.move_active_next(self.rows_len()) {
                    self.clear_secondary_feeds();
                }
                false
            }
            Action::MovePageUp => {
                self.move_selection_page_up();
                false
            }
            Action::MovePageDown => {
                self.move_selection_page_down();
                false
            }
            Action::MoveFirst => {
                self.move_selection_first();
                false
            }
            Action::MoveLast => {
                self.move_selection_last();
                false
            }
            Action::ToggleWatchlistFocus => {
                self.toggle_watchlist_focus();
                false
            }
            Action::ToggleHelp => {
                // Close picker if open, then toggle help
                self.close_picker();
                self.show_help = !self.show_help;
                false
            }
            Action::OpenPicker => {
                self.open_picker();
                false
            }
            Action::PickerApply => {
                self.apply_selected_picker_group();
                false
            }
            Action::BeginFilter => {
                if !self.filter_input_open() {
                    // Seed input with current filter query
                    self.filter_input = Some(self.filter_query.clone().unwrap_or_default());
                }
                false
            }
            Action::FilterChar(ch) => {
                if let Some(buffer) = &mut self.filter_input {
                    buffer.push(ch);
                }
                false
            }
            Action::FilterBackspace => {
                if let Some(buffer) = &mut self.filter_input {
                    buffer.pop();
                }
                false
            }
            Action::FilterApply => {
                if let Some(buffer) = self.filter_input.take() {
                    let trimmed = buffer.trim().to_string();
                    if trimmed.is_empty() {
                        self.filter_query = None;
                    } else {
                        self.filter_query = Some(trimmed);
                    }
                    self.clamp_selection_to_filtered();
                }
                false
            }
            Action::FilterCancel => {
                self.filter_input = None;
                false
            }
            Action::ClearFilter => {
                self.filter_query = None;
                self.filter_input = None;
                self.clamp_selection_to_filtered();
                false
            }
            Action::PickerCancel => {
                self.close_picker();
                false
            }
            Action::RefreshDetailFeeds => {
                self.refresh_detail_feeds();
                false
            }
        }
    }

    pub(super) fn move_selection_page_up(&mut self) {
        if !self.picker_open()
            && self
                .watchlist_context
                .move_active_page_up(self.selection_page_step(), self.rows_len())
        {
            self.clear_secondary_feeds();
        }
    }

    pub(super) fn move_selection_page_down(&mut self) {
        if !self.picker_open()
            && self
                .watchlist_context
                .move_active_page_down(self.selection_page_step(), self.rows_len())
        {
            self.clear_secondary_feeds();
        }
    }

    pub(super) fn move_selection_first(&mut self) {
        if !self.picker_open() && self.watchlist_context.move_active_first(self.rows_len()) {
            self.clear_secondary_feeds();
        }
    }

    pub(super) fn move_selection_last(&mut self) {
        if !self.picker_open() && self.watchlist_context.move_active_last(self.rows_len()) {
            self.clear_secondary_feeds();
        }
    }

    pub(super) fn toggle_watchlist_focus(&mut self) {
        if self.picker_open() {
            return;
        }
        if self.watchlist_context.toggle_active_focus() {
            self.clear_secondary_feeds();
        }
    }

    fn selection_page_step(&self) -> usize {
        10
    }

    pub(super) fn refresh_detail_feeds(&mut self) {
        self.refresh_detail_feeds_at(Instant::now());
    }

    pub(super) fn refresh_detail_feeds_at(&mut self, now: Instant) {
        let (security, symbol) = match self.selected_security_and_display() {
            Some(pair) => pair,
            None => return,
        };
        let loaded_security = security.clone();
        let result = self.client.load_detail_feeds(security);
        let details = crate::tui::model::TuiSecondaryFeedDetail {
            symbol,
            order_book_bids: result
                .order_book
                .as_ref()
                .map(|v| v.bids.len())
                .unwrap_or(0),
            order_book_asks: result
                .order_book
                .as_ref()
                .map(|v| v.asks.len())
                .unwrap_or(0),
            order_book_status: match &result.order_book {
                Ok(_) => "available".into(),
                Err(e) => format!("error: {e}"),
            },
            ticker_items: result.ticker.as_ref().map(|v| v.items.len()).unwrap_or(0),
            ticker_status: match &result.ticker {
                Ok(_) => "available".into(),
                Err(e) => format!("error: {e}"),
            },
            timeline_items: result.timeline.as_ref().map(|v| v.items.len()).unwrap_or(0),
            timeline_status: match &result.timeline {
                Ok(_) => "available".into(),
                Err(e) => format!("error: {e}"),
            },
        };
        self.secondary_feeds = Some(details);
        self.secondary_feeds_security = Some(loaded_security);
        self.schedule_next_secondary_feed_refresh_at(now);
    }
}
