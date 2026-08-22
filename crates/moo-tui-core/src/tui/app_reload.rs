use super::{App, ScreenState};
use crate::tui::{
    ipc::{TuiLoadResult, TuiMembershipResult},
    model::{build_group_picker, build_loaded_model, DataState, LoadedViewModel},
};
use moo::{WatchlistGroupView, WatchlistSymbolView};

impl App {
    pub(super) fn apply_group_activation_view(
        &mut self,
        watchlist: moo::WatchlistView,
        requested_group: Option<String>,
    ) {
        let Some(status) = self.daemon_status.clone() else {
            self.apply_group_activation_error("daemon status unavailable".into());
            return;
        };
        let load = TuiMembershipResult {
            status,
            watchlist,
            groups: None,
            groups_error: None,
            requested_group: requested_group.clone(),
        };
        let model = build_pending_live_model("Connected", &load);
        self.stop_live_updates();
        self.price_flash.clear();
        // P237: make membership authoritative for the newly activated group
        // before the candle-universe reconciliation, so the desired candle set
        // is derived from the final state in one pass.
        let ordered_symbols = membership_symbols(&load.watchlist, requested_group.as_deref())
            .into_iter()
            .map(|entry| entry.symbol.clone())
            .collect::<Vec<_>>();
        let group_name = requested_group
            .clone()
            .unwrap_or_else(|| "watchlist".into());
        if let Ok(snapshot) = crate::tui::watchlist_membership::build_snapshot(
            0,
            moo::WatchlistGroupName::new(group_name).expect("activation group name"),
            ordered_symbols,
            std::time::Instant::now(),
            1,
            load.status.opend.generation,
        ) {
            self.membership =
                crate::tui::watchlist_membership::WatchlistMembershipState::Ready(snapshot);
        }
        self.active_custom_group_members = model
            .details
            .iter()
            .map(|detail| detail.security.clone())
            .collect();
        self.watchlist_context
            .clamp_active_selection_to_len(model.rows.len());
        self.current_group = requested_group;
        self.state = ScreenState::Loaded {
            model,
            last_error: None,
        };
        self.clamp_selection_to_rows();
        // P237: reconcile the authoritative candle universe before the session
        // starts so live candle demand matches the final desired set.
        self.reconcile_candle_universe();
        self.restart_live_updates_for_current_model();
    }

    pub(super) fn apply_group_activation_error(&mut self, message: String) {
        self.publish_status(
            super::UiMessageSeverity::Error,
            super::UiMessageSource::System,
            message,
        );
    }

    pub fn reload(&mut self) {
        self.reload_for_group(self.current_group.clone());
    }

    pub fn reload_for_group(&mut self, requested_group: Option<String>) {
        self.data_integrity.clear_alarm();
        let result = self
            .client
            .load_watchlist_membership(requested_group.clone(), self.request_timeout);
        self.apply_membership_result(result, requested_group);
    }

    pub fn apply_membership_result(
        &mut self,
        result: Result<TuiMembershipResult, String>,
        requested_group: Option<String>,
    ) {
        let previous_loaded = self.current_model().cloned();
        self.stop_live_updates();
        self.price_flash.clear();
        self.state = ScreenState::Loading;
        match result {
            Ok(load) => {
                crate::tui::startup_trace::emit(
                    "watchlist_ready",
                    Some(self.live_session_generation),
                    None,
                    None,
                );
                self.daemon_status = Some(load.status.clone());
                // The raw startup response is pending input only. Do not
                // materialize it as chart-ready Loaded state until the
                // authoritative ordered membership snapshot is accepted.
                let model = build_pending_live_model("Connected", &load);
                let ordered_symbols =
                    membership_symbols(&load.watchlist, requested_group.as_deref())
                        .into_iter()
                        .map(|entry| entry.symbol.clone())
                        .collect::<Vec<_>>();
                let group_name = requested_group
                    .clone()
                    .unwrap_or_else(|| "watchlist".into());
                let snapshot = crate::tui::watchlist_membership::build_snapshot(
                    0,
                    moo::WatchlistGroupName::new(group_name).expect("startup group name"),
                    ordered_symbols,
                    std::time::Instant::now(),
                    1,
                    load.status.opend.generation,
                )
                .expect("startup membership must be unique");
                self.membership = crate::tui::watchlist_membership::WatchlistMembershipState::Ready(
                    snapshot.clone(),
                );
                self.membership_generation = snapshot.generation;
                self.active_custom_group_members = model
                    .details
                    .iter()
                    .map(|detail| detail.security.clone())
                    .collect();
                tracing::info!(
                    target: "watchlist_source_trace",
                    stage = "active_members",
                    group = ?requested_group,
                    symbols = ?self
                        .active_custom_group_members
                        .iter()
                        .map(moo::api::helpers::format_symbol)
                        .collect::<Vec<_>>(),
                    "WATCHLIST_SOURCE_STAGE"
                );
                self.watchlist_context
                    .clamp_active_selection_to_len(model.rows.len());
                self.current_group = requested_group.clone();

                let picker = build_group_picker(load.groups.as_ref(), load.groups_error.as_deref());
                self.visible_group_index = picker
                    .items
                    .iter()
                    .position(|item| requested_group.as_deref() == Some(item.group_name.as_str()))
                    .unwrap_or(0);
                self.group_picker = Some(picker);
                self.reconcile_group_list_after_refresh();

                self.state = ScreenState::Loaded {
                    model,
                    last_error: None,
                };
                crate::tui::startup_trace::milestone("MEMBERSHIP_APPLIED");
                // P200: (re)init/reconcile dual chart-slot bindings.
                self.reconcile_chart_bindings();

                self.set_core_symbols(load.status.diagnostics.core_symbols.clone());

                self.clamp_selection_to_rows();
                // P237: reconcile the authoritative candle universe after chart
                // bindings so the restarted session uses the final desired set.
                self.reconcile_candle_universe();
                self.restart_live_updates_for_current_model();
                // BUGFIX-B05: core-symbol quote refresh and RS1M historical
                // hydration moved to the background startup worker; the main
                // thread must not block the first render on synchronous IPC.
                self.init_rs_pipeline();
            }
            Err(message) => {
                self.stop_live_updates();
                if let Some(model) = previous_loaded {
                    self.watchlist_context
                        .clamp_active_selection_to_len(model.rows.len());
                    self.state = ScreenState::Loaded {
                        model,
                        last_error: Some(message),
                    };
                } else {
                    self.watchlist_context.reset_active_selection();
                    self.state = ScreenState::Error { message };
                }
            }
        }
    }

    pub fn apply_load_result(
        &mut self,
        result: Result<TuiLoadResult, String>,
        requested_group: Option<String>,
    ) {
        let previous_loaded = self.current_model().cloned();
        self.state = ScreenState::Loading;
        match result {
            Ok(load) => {
                let model = build_loaded_model("Connected", &load.status, &load.watchlist);
                self.watchlist_context
                    .clamp_active_selection_to_len(model.rows.len());
                self.current_group = requested_group.clone();

                let picker = build_group_picker(load.groups.as_ref(), load.groups_error.as_deref());
                self.visible_group_index = picker
                    .items
                    .iter()
                    .position(|item| requested_group.as_deref() == Some(item.group_name.as_str()))
                    .unwrap_or(0);
                self.group_picker = Some(picker);
                self.reconcile_group_list_after_refresh();

                self.state = ScreenState::Loaded {
                    model,
                    last_error: None,
                };

                self.clamp_selection_to_rows();
                self.clamp_detail_scroll();
                // P200: (re)init/reconcile dual chart-slot bindings.
                self.reconcile_chart_bindings();
                // Initialize the RS pipeline to compute chart data
                self.init_rs_pipeline();
            }
            Err(message) => {
                if let Some(model) = previous_loaded {
                    self.watchlist_context
                        .clamp_active_selection_to_len(model.rows.len());
                    self.state = ScreenState::Loaded {
                        model,
                        last_error: Some(message),
                    };
                } else {
                    self.watchlist_context.reset_active_selection();
                    self.stop_live_updates();
                    self.state = ScreenState::Error { message };
                }
            }
        }
    }
}

fn build_pending_live_model(connection_label: &str, load: &TuiMembershipResult) -> LoadedViewModel {
    let symbols = membership_symbols(&load.watchlist, load.requested_group.as_deref());
    tracing::info!(
        target: "watchlist_source_trace",
        stage = "model_rows",
        group = ?load.requested_group,
        symbols = ?symbols
            .iter()
            .map(|symbol| moo::api::helpers::format_symbol(&symbol.symbol))
            .collect::<Vec<_>>(),
        "WATCHLIST_SOURCE_STAGE"
    );
    let rows = symbols
        .iter()
        .map(|symbol| crate::tui::model::WatchlistTableRow {
            security: symbol.symbol.clone(),
            symbol: crate::tui::display_code::display_security(&symbol.symbol),
            last: "--".to_string(),
            change: "--".to_string(),
            change_rate: "--".to_string(),
            snapshot_source: "pending".to_string(),
            min3: "-".to_string(),
            min15: "-".to_string(),
            min60: "-".to_string(),
            errors: "waiting".to_string(),
            live_state: crate::tui::model::LiveRowState::Pending,
            rolling_3m_pct: None,
        })
        .collect::<Vec<_>>();
    let details = symbols
        .iter()
        .map(|symbol| crate::tui::model::SelectedSymbolDetail {
            security: symbol.symbol.clone(),
            symbol: crate::tui::display_code::display_security(&symbol.symbol),
            name: symbol
                .display
                .name
                .clone()
                .unwrap_or_else(|| symbol.display.code.clone()),
            snapshot: "-".to_string(),
            snapshot_source: "pending".to_string(),
            last: "--".to_string(),
            change: "--".to_string(),
            change_rate: "--".to_string(),
            open: "--".to_string(),
            high: "--".to_string(),
            low: "--".to_string(),
            prev_close: "--".to_string(),
            volume: "--".to_string(),
            turnover: "--".to_string(),
            turnover_rate: "--".to_string(),
            amplitude: "--".to_string(),
            updated_at: "pending".to_string(),
            candles: Vec::new(),
            errors: vec!["pending live BasicQuote".to_string()],
        })
        .collect::<Vec<_>>();

    LoadedViewModel {
        membership_generation: None,
        rows,
        details,
        status: crate::tui::model::build_status_summary(connection_label, &load.status),
        data_state: if symbols.is_empty() {
            DataState::Empty
        } else {
            DataState::Partial
        },
        empty_message: pending_empty_message(&load.watchlist, load.requested_group.as_deref()),
    }
}

fn membership_symbols<'a>(
    watchlist: &'a moo::WatchlistView,
    requested_group: Option<&str>,
) -> Vec<&'a WatchlistSymbolView> {
    let mut symbols = Vec::new();
    for group in &watchlist.groups {
        if group_matches(group, requested_group) {
            symbols.extend(group.symbols.iter());
        }
    }
    // Preserve the daemon membership response order. The accepted startup
    // membership response is the authoritative ordering input; sorting here
    // would create a provisional alphabetical model before reconciliation.
    symbols.dedup_by(|a, b| a.symbol == b.symbol);
    symbols
}

fn group_matches(group: &WatchlistGroupView, requested_group: Option<&str>) -> bool {
    requested_group.is_some_and(|requested| group.name == requested)
}

fn pending_empty_message(
    watchlist: &moo::WatchlistView,
    requested_group: Option<&str>,
) -> Option<String> {
    if requested_group.is_some() && membership_symbols(watchlist, requested_group).is_empty() {
        return Some("No symbols in this group".to_string());
    }
    if watchlist.total_symbols == 0 {
        Some("No watchlist symbols available".to_string())
    } else {
        None
    }
}
