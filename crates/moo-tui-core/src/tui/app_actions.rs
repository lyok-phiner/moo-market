use super::{App, MainPanelFocus, UiMessageSeverity, UiMessageSource};
use crate::tui::input::Action;
use crate::tui::model::TuiPage;

/// P237 — outcome of one authoritative candle-universe reconciliation.
pub(super) struct CandleUniverseReconcileOutcome {
    pub(super) diff: moo_domain::CandleResourceDiff,
    pub(super) restarted: bool,
}

impl App {
    pub fn apply(&mut self, action: Action) -> bool {
        let action_name = format!("{action:?}");
        if self.input_trace_enabled() {
            tracing::info!(
                target: "tui_input_trace",
                event = "ACTION_APPLY_ENTER",
                action = %action_name,
                selected_symbol = %self.input_trace_selected_symbol(),
                modal_state = self.input_trace_modal_state(),
                benchmark_picker_open = self.benchmark_picker_open(),
                "production action apply entered"
            );
        }
        let quit = self.apply_inner(action);
        if self.input_trace_enabled() {
            tracing::info!(
                target: "tui_input_trace",
                event = "ACTION_APPLY_EXIT",
                action = %action_name,
                selected_symbol = %self.input_trace_selected_symbol(),
                modal_state = self.input_trace_modal_state(),
                benchmark_picker_open = self.benchmark_picker_open(),
                "production action apply exited"
            );
        }
        quit
    }

    fn apply_inner(&mut self, action: Action) -> bool {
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
        if self.benchmark_picker_open() {
            match action {
                Action::PickerApply => self.apply_benchmark_picker(),
                Action::PickerCancel => self.close_benchmark_picker(),
                Action::MoveUp => self.move_benchmark_picker(-1),
                Action::MoveDown => self.move_benchmark_picker(1),
                _ => {}
            }
            return false;
        }
        // P234: chart symbol picker consumes its own actions.
        if self.chart_symbol_picker_open() {
            match action {
                Action::PickerApply => self.apply_chart_symbol_picker(),
                Action::PickerCancel => self.close_chart_symbol_picker(),
                Action::MoveUp => {
                    if let Some(picker) = self.chart_symbol_picker.as_mut() {
                        picker.move_up();
                    }
                }
                Action::MoveDown => {
                    if let Some(picker) = self.chart_symbol_picker.as_mut() {
                        picker.move_down();
                    }
                }
                _ => {}
            }
            return false;
        }
        if let Some(route) = super::app_modal_routing::modal_route(&action) {
            self.commit_modal_route(route);
            return false;
        }

        match action {
            Action::AssignChartSymbol => {
                // P200: assign the currently selected Watchlist symbol to the
                // active chart slot only. No-op when there is no selected row.
                if let Some(security) = self.selected_row_security() {
                    let slot = self.chart_view.active();
                    self.chart_view.assign_active(security.clone());
                    self.reconcile_candle_universe();
                    self.publish_status(
                        UiMessageSeverity::Info,
                        UiMessageSource::System,
                        format!(
                            "Chart slot {:?} ← {}",
                            slot,
                            moo::api::helpers::format_symbol(&security)
                        ),
                    );
                }
                false
            }
            Action::CycleChartSlot => {
                // P200: switch the active chart slot; bindings are preserved.
                self.chart_view.switch_active();
                let symbol = self
                    .chart_view
                    .security(self.chart_view.active())
                    .map(moo::api::helpers::format_symbol)
                    .unwrap_or_else(|| "—".to_string());
                self.publish_status(
                    UiMessageSeverity::Info,
                    UiMessageSource::System,
                    format!(
                        "Active chart slot: {:?} ({symbol})",
                        self.chart_view.active()
                    ),
                );
                false
            }
            Action::ToggleDiagnostics => {
                let enabled = false;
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
            Action::RefreshStaticMetadata => {
                self.apply_static_metadata_refresh();
                false
            }
            Action::ToggleStatus => {
                self.show_status = !self.show_status;
                false
            }
            Action::OpenBenchmarkPicker => {
                self.open_benchmark_picker();
                false
            }
            Action::Enter => {
                if self.main_panel_focus == MainPanelFocus::ChartArea {
                    // P234: open chart symbol picker for the active slot.
                    self.open_chart_symbol_picker();
                } else if self.main_panel_focus == MainPanelFocus::Watchlist
                    && self.visible_groups_focused()
                {
                    self.activate_visible_group();
                } else if self.main_panel_focus == MainPanelFocus::Watchlist {
                    // WSB-001: bind the selected Watchlist Security to Chart
                    // Slot B via the canonical Slot B transition path.
                    // (Replaces the previous Watchlist stock-detail shortcut.)
                    self.bind_selected_watchlist_security_to_slot_b();
                } else if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
                    self.open_stock_detail_from_current_selection();
                }
                false
            }
            Action::ToggleDetail => {
                self.open_detail_panel();
                false
            }
            Action::MoveUp => {
                if self.benchmark_picker_open() {
                    self.move_benchmark_picker(-1);
                } else if self.picker_open() {
                    self.move_picker_up();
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
                self.reorder_selected_watchlist(moo::WatchlistMoveDirection::Up);
                false
            }
            Action::ReorderDown => {
                self.reorder_selected_watchlist(moo::WatchlistMoveDirection::Down);
                false
            }
            Action::MoveDown => {
                if self.benchmark_picker_open() {
                    self.move_benchmark_picker(1);
                } else if self.picker_open() {
                    self.move_picker_down();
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
                if self.main_panel_focus == MainPanelFocus::ChartArea {
                    // P234: Left/Right switches the active chart slot A ↔ B.
                    self.chart_view.switch_active();
                } else if self.visible_groups_focused() {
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
            Action::AddSelectedSymbolToWatchlist => {
                if self.visible_symbols_focused() {
                    self.watchlist_mutation(moo::WatchlistModifyOperation::Add);
                }
                false
            }
            Action::RemoveSelectedSymbolFromWatchlist => {
                if self.visible_symbols_focused() {
                    self.watchlist_mutation(moo::WatchlistModifyOperation::MoveOut);
                }
                false
            }
            Action::ToggleHelp
            | Action::OpenPicker
            | Action::PickerApply
            | Action::PickerCancel
            | Action::BeginManualAdd
            | Action::ManualAddChar(_)
            | Action::ManualAddBackspace
            | Action::ManualAddClear
            | Action::ManualAddSubmit
            | Action::ManualAddCancel => unreachable!("modal action was not classified"),
        }
    }

    pub(super) fn move_selection_page_up(&mut self) {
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

    fn watchlist_mutation(&mut self, operation: moo::WatchlistModifyOperation) {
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
        security: moo::Security,
        operation: moo::WatchlistModifyOperation,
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
            mutation_symbol = %moo::api::helpers::format_symbol(&security),
            mutation_request_group = group_name.as_str(),
            membership_generation = self.membership_generation,
            "dispatching watchlist mutation"
        );
        let symbol_label = moo::api::helpers::format_symbol(&security);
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
                    moo::WatchlistModifyOperation::Add => {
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

    pub(super) fn toggle_panel_focus(&mut self) {
        self.main_panel_focus = match self.main_panel_focus {
            MainPanelFocus::Watchlist => {
                // P234: Watchlist → ChartArea
                MainPanelFocus::ChartArea
            }
            MainPanelFocus::ChartArea => {
                if self.etf_market_has_items() {
                    MainPanelFocus::EtfBenchmark
                } else if self.show_detail {
                    MainPanelFocus::DetailPanel
                } else {
                    MainPanelFocus::Watchlist
                }
            }
            MainPanelFocus::EtfBenchmark => {
                if self.show_detail {
                    MainPanelFocus::DetailPanel
                } else {
                    MainPanelFocus::Watchlist
                }
            }
            MainPanelFocus::Industry => {
                if self.show_detail {
                    MainPanelFocus::DetailPanel
                } else {
                    MainPanelFocus::Watchlist
                }
            }
            MainPanelFocus::DetailPanel => MainPanelFocus::Watchlist,
        };
    }

    /// P192: explicit user-driven static metadata refresh. Sends one
    /// RefreshStaticMetadata IPC and surfaces a terminal Success /
    /// RateLimited / Error message.
    pub(super) fn apply_static_metadata_refresh(&mut self) {
        self.publish_status(
            UiMessageSeverity::Info,
            UiMessageSource::System,
            "Refreshing watchlist metadata...".into(),
        );
        match self.client.refresh_static_metadata() {
            Ok(view) => match view.status {
                moo::ipc::StaticMetadataRefreshStatus::Success => {
                    self.publish_status(
                        UiMessageSeverity::Success,
                        UiMessageSource::System,
                        format!("Watchlist metadata refreshed (revision {})", view.revision),
                    );
                    // P194: an authoritative refresh reaches Ready and clears
                    // stale. Mirror it into the local status so the indicator
                    // drops immediately (the daemon also pushes StatusChanged).
                    if let Some(status) = self.daemon_status.as_mut() {
                        status.static_metadata_stale = false;
                    }
                    // Re-derive group view from the (refreshed) daemon state.
                    self.refresh_groups_if_empty();
                }
                moo::ipc::StaticMetadataRefreshStatus::RateLimited => {
                    self.publish_status(
                        UiMessageSeverity::Warning,
                        UiMessageSource::System,
                        format!(
                            "Refresh rate-limited; try again in {}s",
                            view.retry_after_ms.unwrap_or(0) / 1000
                        ),
                    );
                }
                moo::ipc::StaticMetadataRefreshStatus::Failed => {
                    self.publish_status(
                        UiMessageSeverity::Error,
                        UiMessageSource::System,
                        format!(
                            "Refresh failed: {}",
                            view.error.as_deref().unwrap_or("unknown error")
                        ),
                    );
                }
            },
            Err(e) => {
                self.publish_status(
                    UiMessageSeverity::Error,
                    UiMessageSource::System,
                    format!("Refresh failed: {e}"),
                );
            }
        }
    }

    // ────────────────────────────────────────────────
    // WSB-001 — Watchlist Enter → canonical Slot B binding
    // ────────────────────────────────────────────────

    /// Bind the authoritative selected Watchlist row's `Security` to Chart
    /// Slot B.
    ///
    /// Thin wrapper over the exact canonical Slot B transition path used by
    /// the chart symbol picker (`set_security_for` + one candle-universe
    /// reconcile); no parallel binding lifecycle or Watchlist-specific
    /// subscription logic is introduced. Active-slot focus is untouched,
    /// matching `apply_chart_symbol_picker` semantics.
    pub(super) fn bind_selected_watchlist_security_to_slot_b(&mut self) {
        let Some(security) = self.selected_row_security() else {
            return; // no valid selected row: safe no-op
        };
        if self
            .chart_view
            .security(crate::tui::chart_view::ChartSlot::B)
            == Some(&security)
        {
            return; // same-symbol dedup: true no-op (no churn, no status spam)
        }
        let slot = crate::tui::chart_view::ChartSlot::B;
        self.chart_view.set_security_for(slot, security.clone());
        self.reconcile_candle_universe();
        self.publish_status(
            UiMessageSeverity::Info,
            UiMessageSource::System,
            format!(
                "Chart slot {:?} ← {}",
                slot,
                moo::api::helpers::format_symbol(&security)
            ),
        );
    }

    // ────────────────────────────────────────────────
    // P234 — chart symbol picker
    // ────────────────────────────────────────────────

    pub fn chart_symbol_picker_open(&self) -> bool {
        self.chart_symbol_picker.is_some()
    }

    pub fn chart_symbol_picker(&self) -> Option<&crate::tui::model::ChartSymbolPickerState> {
        self.chart_symbol_picker.as_ref()
    }

    pub(super) fn open_chart_symbol_picker(&mut self) {
        let target_slot = self.chart_view.active();
        let securities: Vec<moo::Security> = self
            .visible_rows()
            .iter()
            .map(|row| row.security.clone())
            .collect();
        self.chart_symbol_picker = Some(crate::tui::model::ChartSymbolPickerState::new(
            target_slot,
            &securities,
        ));
    }

    pub(super) fn apply_chart_symbol_picker(&mut self) {
        if let Some(picker) = self.chart_symbol_picker.take() {
            if let Some(security) = picker.selected_security().cloned() {
                let slot = picker.target_slot;
                self.chart_view.set_security_for(slot, security.clone());
                self.reconcile_candle_universe();
                self.publish_status(
                    UiMessageSeverity::Info,
                    UiMessageSource::System,
                    format!(
                        "Chart slot {:?} ← {}",
                        slot,
                        moo::api::helpers::format_symbol(&security)
                    ),
                );
            }
        }
    }

    pub(super) fn close_chart_symbol_picker(&mut self) {
        self.chart_symbol_picker = None;
    }

    // ────────────────────────────────────────────────
    // P237 — authoritative candle universe reconciliation
    // ────────────────────────────────────────────────

    /// Authoritative desired candle-universe symbol set.
    ///
    /// Policy: the **entire current Watchlist**, unioned with any chart-slot
    /// bound security that is temporarily outside the Watchlist. Ordering is
    /// deterministic: Watchlist order first, then chart-only extras in slot
    /// order (A, then B). Deduplication uses full `Security` identity.
    pub(super) fn desired_candle_symbols(&self) -> Vec<moo::Security> {
        let mut desired: Vec<moo::Security> = Vec::new();
        if let Some(snapshot) = self.membership.snapshot() {
            desired.extend(snapshot.ordered_symbols.iter().cloned());
        } else {
            // No authoritative membership snapshot yet (cold start before the
            // first membership load): fall back to current model rows so warm
            // bootstrap still yields full-watchlist coverage.
            for row in self.visible_rows() {
                desired.push(row.security.clone());
            }
        }
        for bound in self.chart_view.bound_securities() {
            if !desired.contains(&bound) {
                desired.push(bound);
            }
        }
        desired
    }

    /// Single authoritative reconciliation of the candle universe.
    ///
    /// Derives the desired set from authoritative state (full current
    /// Watchlist ∪ chart-slot bindings), applies exactly one
    /// `CandleChartUniverse::transition`, and restarts the live session when
    /// new symbols were added while an active live session exists.
    pub(super) fn reconcile_candle_universe(&mut self) -> CandleUniverseReconcileOutcome {
        let desired = self.desired_candle_symbols();
        let diff = self.candle_universe.transition(desired);
        tracing::info!(
            target = "candle_lifecycle",
            generation = self.candle_universe.generation,
            added = ?diff.added.iter().map(moo::api::helpers::format_symbol).collect::<Vec<_>>(),
            removed = ?diff.removed.iter().map(moo::api::helpers::format_symbol).collect::<Vec<_>>(),
            order_changed = diff.order_changed,
            "P237_CANDLE_UNIVERSE_RECONCILE"
        );
        let mut restarted = false;
        if !diff.added.is_empty() && self.initial_load_started && self.live_updates.is_some() {
            self.restart_live_updates_for_current_model();
            restarted = true;
        }
        CandleUniverseReconcileOutcome { diff, restarted }
    }
}
