use super::{App, MainPanelFocus, UiMessageSeverity, UiMessageSource};
use crate::api::helpers::format_symbol;
use crate::tui::input::Action;
use crate::tui::model::TuiPage;

impl App {
    pub fn apply(&mut self, action: Action) -> bool {
        if self.benchmark_picker_open() {
            return self.apply_benchmark_picker_action(action);
        }
        if self.page == TuiPage::StockDetail {
            if matches!(action, Action::Quit | Action::Back) {
                self.restore_stock_detail_origin();
            }
            return false;
        }

        if self.main_panel_focus == MainPanelFocus::DetailPanel
            && self.apply_detail_scroll_action(&action)
        {
            return false;
        }
        if let Some(route) = super::app_modal_routing::modal_route(&action) {
            self.commit_modal_route(route);
            return false;
        }

        match action {
            Action::ToggleDiagnostics => {
                self.show_rs_inspector = !self.show_rs_inspector;
                let enabled = crate::tui::diagnostics::toggle();
                self.publish_status(
                    UiMessageSeverity::Info,
                    UiMessageSource::System,
                    format!(
                        "Diagnostics {} (F12)",
                        if enabled { "enabled" } else { "disabled" }
                    ),
                );
                false
            }
            Action::Quit => true,
            Action::Back => false,
            Action::Reload => {
                self.startup_retry_attempt = 0;
                self.startup_retry_at = None;
                self.load_initial();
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
            Action::Enter => {
                if self.main_panel_focus == MainPanelFocus::Watchlist
                    && self.visible_groups_focused()
                {
                    self.activate_visible_group();
                } else if matches!(
                    self.main_panel_focus,
                    MainPanelFocus::Watchlist
                        | MainPanelFocus::PeriodRank
                        | MainPanelFocus::EtfBenchmark
                ) {
                    self.open_stock_detail_from_current_selection();
                }
                false
            }
            Action::ToggleDetail => {
                self.open_detail_panel();
                false
            }
            Action::MoveUp => {
                if self.picker_open() {
                    self.move_picker_up();
                } else if self.main_panel_focus == MainPanelFocus::PeriodRank {
                    self.move_rank_selection_previous();
                } else if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
                    self.etf_market.move_selection(-1);
                } else if !self.visible_groups_focused()
                    && self.watchlist_context.move_active_previous(self.rows_len())
                {
                    self.detail_scroll.reset();
                }
                false
            }
            Action::ReorderUp => {
                self.reorder_selected_watchlist(crate::WatchlistMoveDirection::Up);
                false
            }
            Action::ReorderDown => {
                self.reorder_selected_watchlist(crate::WatchlistMoveDirection::Down);
                false
            }
            Action::MoveDown => {
                if self.picker_open() {
                    self.move_picker_down();
                } else if self.main_panel_focus == MainPanelFocus::PeriodRank {
                    self.move_rank_selection_next();
                } else if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
                    self.etf_market.move_selection(1);
                } else if !self.visible_groups_focused()
                    && self.watchlist_context.move_active_next(self.rows_len())
                {
                    self.detail_scroll.reset();
                }
                false
            }
            direction @ (Action::MoveLeft | Action::MoveRight) => {
                if self.visible_groups_focused() {
                    self.move_visible_group(if direction == Action::MoveLeft { -1 } else { 1 });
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
            Action::TogglePanelFocus => {
                self.toggle_panel_focus();
                false
            }
            Action::FocusWatchlistPanel => {
                if self.main_panel_focus == MainPanelFocus::Watchlist {
                    self.toggle_visible_group_focus();
                } else {
                    self.main_panel_focus = MainPanelFocus::Watchlist;
                }
                false
            }
            Action::FocusRankPanel => {
                self.main_panel_focus = MainPanelFocus::PeriodRank;
                false
            }
            Action::AddSelectedSymbolToWatchlist => {
                if self.visible_symbols_focused() {
                    self.watchlist_mutation(crate::WatchlistModifyOperation::Add);
                }
                false
            }
            Action::RemoveSelectedSymbolFromWatchlist => {
                if self.visible_symbols_focused() {
                    self.watchlist_mutation(crate::WatchlistModifyOperation::MoveOut);
                }
                false
            }
            Action::AddSelectedRankToWatchlist => {
                self.add_selected_rank_to_watchlist();
                false
            }
            Action::ToggleHelp
            | Action::OpenPicker
            | Action::PickerApply
            | Action::PickerCancel
            | Action::OpenBenchmarkPicker
            | Action::BenchmarkPickerApply
            | Action::BenchmarkPickerCancel
            | Action::BenchmarkPickerSearch
            | Action::BenchmarkPickerChar(_)
            | Action::BenchmarkPickerBackspace
            | Action::BenchmarkPickerClear
            | Action::BeginManualAdd
            | Action::ManualAddChar(_)
            | Action::ManualAddBackspace
            | Action::ManualAddClear
            | Action::ManualAddSubmit
            | Action::ManualAddCancel => unreachable!("modal action was not classified"),
        }
    }

    pub(super) fn move_selection_page_up(&mut self) {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.move_rank_selection_by_page(false);
            return;
        }
        if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
            self.etf_market.move_selection(-10);
            return;
        }
        if !self.picker_open()
            && self
                .watchlist_context
                .move_active_page_up(10, self.rows_len())
        {
            self.detail_scroll.reset();
        }
    }

    pub(super) fn move_selection_page_down(&mut self) {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.move_rank_selection_by_page(true);
            return;
        }
        if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
            self.etf_market.move_selection(10);
            return;
        }
        if !self.picker_open()
            && self
                .watchlist_context
                .move_active_page_down(10, self.rows_len())
        {
            self.detail_scroll.reset();
        }
    }

    pub(super) fn move_selection_first(&mut self) {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.set_rank_selection_index(0);
            return;
        }
        if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
            self.etf_market.selected_index = Some(0);
            self.etf_market.move_selection(0);
            return;
        }
        if !self.picker_open() && self.watchlist_context.move_active_first(self.rows_len()) {
            self.detail_scroll.reset();
        }
    }

    pub(super) fn move_selection_last(&mut self) {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            self.set_rank_selection_index(self.period_rank.rows_len().saturating_sub(1));
            return;
        }
        if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
            let len = self.etf_market.unified().len();
            if len == 0 {
                self.etf_market.selected_index = None;
            } else {
                self.etf_market.selected_index = Some(len - 1);
            }
            return;
        }
        if !self.picker_open() && self.watchlist_context.move_active_last(self.rows_len()) {
            self.detail_scroll.reset();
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
        self.watchlist_mutation_for(security, operation, "selected");
    }

    pub(super) fn watchlist_mutation_for(
        &mut self,
        security: crate::Security,
        operation: crate::WatchlistModifyOperation,
        mutation_source: &'static str,
    ) {
        let group_name = match self.membership.mutation_group() {
            Ok(group) => group.clone(),
            Err(error) => {
                self.publish_status(
                    UiMessageSeverity::Warning,
                    UiMessageSource::WatchlistMutation,
                    error.to_string(),
                );
                return;
            }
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
        tracing::info!(
            watchlist_group_state = ?self.membership,
            watchlist_group_name = group_name.as_str(),
            mutation_source,
            mutation_symbol = %crate::api::helpers::format_symbol(&security),
            mutation_request_group = group_name.as_str(),
            membership_generation = self.membership_generation,
            "dispatching watchlist mutation"
        );
        let symbol_label = crate::api::helpers::format_symbol(&security);
        let base_connection_generation = self
            .membership
            .snapshot()
            .map_or(0, |snapshot| snapshot.connection_generation);
        let cmd = crate::tui::watchlist_mutation::WatchlistMutationCommand {
            request_id,
            mutation_id: request_id,
            base_membership_generation: self.membership_generation,
            base_connection_generation,
            symbol: security.clone(),
            group_name: group_name.clone(),
            operation,
            socket_path: socket,
        };
        if crate::tui::watchlist_mutation::dispatch_mutation(&self.wl_cmd_tx, cmd) {
            self.wl_pending = Some(crate::tui::watchlist_mutation::PendingWatchlistMutation {
                request_id,
                symbol: security.clone(),
                group_name: group_name.clone(),
                operation,
            });
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::WatchlistMutation,
                match operation {
                    crate::WatchlistModifyOperation::Add => {
                        format!("Adding {symbol_label} to {}…", group_name.as_str())
                    }
                    _ => format!("Removing {symbol_label} from {}…", group_name.as_str()),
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
        let symbol = format_symbol(&security);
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
            current.saturating_add(10)
        } else {
            current.saturating_sub(10)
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

    pub(super) fn toggle_panel_focus(&mut self) {
        self.main_panel_focus = match self.main_panel_focus {
            MainPanelFocus::Watchlist => {
                if self.etf_market_has_items() {
                    MainPanelFocus::EtfBenchmark
                } else {
                    MainPanelFocus::PeriodRank
                }
            }
            MainPanelFocus::EtfBenchmark => MainPanelFocus::PeriodRank,
            MainPanelFocus::Industry => MainPanelFocus::PeriodRank,
            MainPanelFocus::PeriodRank => {
                if self.show_detail {
                    MainPanelFocus::DetailPanel
                } else {
                    MainPanelFocus::Watchlist
                }
            }
            MainPanelFocus::DetailPanel => MainPanelFocus::Watchlist,
        };
    }
}
