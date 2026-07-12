use std::time::Instant;

use super::{App, MainPanelFocus, UiMessageSeverity, UiMessageSource};
use crate::tui::input::Action;

fn format_security(security: &crate::Security) -> String {
    let market = match &security.market {
        crate::Market::Us => "US",
        crate::Market::Hk => "HK",
        crate::Market::Cn => "CN",
        crate::Market::Unknown(value) => value,
    };
    format!("{market}.{}", security.code)
}

impl App {
    pub fn apply(&mut self, action: Action) -> bool {
        match action {
            Action::Quit => true,
            Action::Reload => {
                self.reload();
                false
            }
            Action::RefreshConfiguredMembership => {
                if !self.refresh_membership(
                    crate::tui::watchlist_membership::MembershipRefreshReason::Manual,
                ) {
                    self.publish_status(
                        UiMessageSeverity::Info,
                        UiMessageSource::System,
                        "Watchlist membership refresh already pending".into(),
                    );
                }
                false
            }
            Action::ToggleStatus => {
                self.show_status = !self.show_status;
                false
            }
            Action::CycleTheme => {
                self.cycle_theme();
                false
            }
            Action::MoveUp => {
                if self.picker_open() {
                    self.move_picker_up();
                } else if self.main_panel_focus == MainPanelFocus::PeriodRank {
                    self.move_rank_selection_previous();
                } else if self.watchlist_context.move_active_previous(self.rows_len()) {
                    self.clear_secondary_feeds();
                }
                false
            }
            Action::MoveDown => {
                if self.picker_open() {
                    self.move_picker_down();
                } else if self.main_panel_focus == MainPanelFocus::PeriodRank {
                    self.move_rank_selection_next();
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
            Action::FocusWatchlistPanel => {
                self.main_panel_focus = MainPanelFocus::Watchlist;
                false
            }
            Action::FocusRankPanel => {
                self.main_panel_focus = MainPanelFocus::PeriodRank;
                false
            }
            Action::AddSelectedSymbolToWatchlist => {
                self.watchlist_mutation(crate::WatchlistModifyOperation::Add);
                false
            }
            Action::RemoveSelectedSymbolFromWatchlist => {
                self.watchlist_mutation(crate::WatchlistModifyOperation::MoveOut);
                false
            }
            Action::AddSelectedRankToWatchlist => {
                self.add_selected_rank_to_watchlist();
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
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.move_rank_selection_by_page(false);
            return;
        }
        if !self.picker_open()
            && self
                .watchlist_context
                .move_active_page_up(self.selection_page_step(), self.rows_len())
        {
            self.clear_secondary_feeds();
        }
    }

    pub(super) fn move_selection_page_down(&mut self) {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.move_rank_selection_by_page(true);
            return;
        }
        if !self.picker_open()
            && self
                .watchlist_context
                .move_active_page_down(self.selection_page_step(), self.rows_len())
        {
            self.clear_secondary_feeds();
        }
    }

    pub(super) fn move_selection_first(&mut self) {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.set_rank_selection_index(0);
            return;
        }
        if !self.picker_open() && self.watchlist_context.move_active_first(self.rows_len()) {
            self.clear_secondary_feeds();
        }
    }

    pub(super) fn move_selection_last(&mut self) {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.set_rank_selection_index(self.period_rank.rows_len().saturating_sub(1));
            return;
        }
        if !self.picker_open() && self.watchlist_context.move_active_last(self.rows_len()) {
            self.clear_secondary_feeds();
        }
    }

    fn watchlist_mutation(&mut self, operation: crate::WatchlistModifyOperation) {
        let Some(security) = self.selected_security() else {
            self.publish_status(
                UiMessageSeverity::Warning,
                UiMessageSource::System,
                "No symbol selected".to_string(),
            );
            return;
        };
        if self.wl_pending.is_some() {
            self.publish_status(
                UiMessageSeverity::Warning,
                UiMessageSource::WatchlistMutation,
                "A watchlist request is already pending".to_string(),
            );
            return;
        }
        let request_id = self.wl_allocator.next_id();
        let socket = self.client.socket_path().to_string();
        let symbol_label = crate::api::helpers::format_symbol(&security);
        let cmd = crate::tui::watchlist_mutation::WatchlistMutationCommand {
            request_id,
            symbol: security.clone(),
            operation,
            socket_path: socket,
        };
        if crate::tui::watchlist_mutation::dispatch_mutation(&self.wl_cmd_tx, cmd) {
            self.wl_pending = Some(crate::tui::watchlist_mutation::PendingWatchlistMutation {
                request_id,
                symbol: security.clone(),
                operation,
            });
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::WatchlistMutation,
                match operation {
                    crate::WatchlistModifyOperation::Add => {
                        format!("Adding {symbol_label} to watchlist…")
                    }
                    _ => format!("Removing {symbol_label} from watchlist…"),
                },
            );
        } else {
            self.publish_status(
                UiMessageSeverity::Error,
                UiMessageSource::WatchlistMutation,
                "Watchlist worker is not available".to_string(),
            );
        }
    }

    pub(super) fn add_selected_rank_to_watchlist(&mut self) {
        if self.main_panel_focus != MainPanelFocus::PeriodRank {
            return;
        }
        let Some(group) = self.current_group.clone() else {
            self.publish_status(
                UiMessageSeverity::Warning,
                UiMessageSource::System,
                "select a custom group before adding rank symbols".into(),
            );
            return;
        };
        let Some(security) = self.selected_rank_security() else {
            self.publish_status(
                UiMessageSeverity::Warning,
                UiMessageSource::System,
                "No selected rank symbol to add".into(),
            );
            return;
        };
        let symbol = format_security(&security);
        if self.rank_symbol_is_watchlist_member(&security) {
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::System,
                format!("Already in Watchlist: {symbol}"),
            );
            return;
        }
        match self
            .client
            .add_symbols_to_custom_group(&group, vec![security])
        {
            Ok(()) => {
                self.reload_for_group(Some(group));
                self.publish_status(
                    UiMessageSeverity::Success,
                    UiMessageSource::System,
                    format!("Added {symbol} to Watchlist"),
                );
            }
            Err(error) => {
                self.publish_status(
                    UiMessageSeverity::Error,
                    UiMessageSource::System,
                    format!("Add failed: {error}"),
                );
            }
        }
    }

    pub(super) fn move_rank_selection_previous(&mut self) {
        let index = self
            .period_rank_selection_index
            .unwrap_or(0)
            .saturating_sub(1);
        self.set_rank_selection_index(index);
    }

    pub(super) fn move_rank_selection_next(&mut self) {
        let index = self
            .period_rank_selection_index
            .unwrap_or(0)
            .saturating_add(1);
        self.set_rank_selection_index(index);
    }

    fn move_rank_selection_by_page(&mut self, down: bool) {
        let current = self.period_rank_selection_index.unwrap_or(0);
        let next = if down {
            current.saturating_add(self.selection_page_step())
        } else {
            current.saturating_sub(self.selection_page_step())
        };
        self.set_rank_selection_index(next);
    }

    fn set_rank_selection_index(&mut self, index: usize) {
        let Some(result) = self.period_rank().result() else {
            self.period_rank_selection = None;
            self.period_rank_selection_index = None;
            return;
        };
        let resolved = index.min(result.entries.len().saturating_sub(1));
        self.period_rank_selection = result
            .entries
            .get(resolved)
            .map(|entry| entry.security.clone());
        self.period_rank_selection_index = self.period_rank_selection.as_ref().map(|_| resolved);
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
