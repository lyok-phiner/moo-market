use super::{App, ScreenState};
use crate::{
    tui::{
        ipc::{TuiLoadResult, TuiMembershipResult},
        model::{build_group_picker, build_loaded_model, DataState, LoadedViewModel},
    },
    Market, WatchlistGroupView, WatchlistSymbolView,
};

impl App {
    pub fn reload(&mut self) {
        self.reload_for_group(self.current_group.clone());
    }

    pub fn reload_for_group(&mut self, requested_group: Option<String>) {
        self.data_integrity.clear_alarm();
        let result = self
            .client
            .load_watchlist_membership(requested_group.clone());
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
                let model = build_pending_live_model("Connected", &load);
                self.watchlist_context
                    .clamp_active_selection_to_len(model.rows.len());
                self.current_group = requested_group;

                let picker = build_group_picker(load.groups.as_ref(), load.groups_error.as_deref());
                self.group_picker = Some(picker);

                self.state = ScreenState::Loaded {
                    model,
                    last_error: None,
                };

                self.set_core_symbols(load.status.diagnostics.core_symbols.clone());

                self.clamp_selection_to_filtered();
                self.clear_secondary_feeds();
                self.restart_live_updates_for_current_model();
                // Fetch cached BasicQuote views for core symbols so the panel
                // populates immediately without waiting for the next market push.
                self.refresh_core_quotes();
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
                    if !self.secondary_feeds_current_for_selection() {
                        self.clear_secondary_feeds();
                    }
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
                self.current_group = requested_group;

                let picker = build_group_picker(load.groups.as_ref(), load.groups_error.as_deref());
                self.group_picker = Some(picker);

                self.state = ScreenState::Loaded {
                    model,
                    last_error: None,
                };

                self.clamp_selection_to_filtered();
                if !self.secondary_feeds_current_for_selection() {
                    self.clear_secondary_feeds();
                }
            }
            Err(message) => {
                if let Some(model) = previous_loaded {
                    self.watchlist_context
                        .clamp_active_selection_to_len(model.rows.len());
                    self.state = ScreenState::Loaded {
                        model,
                        last_error: Some(message),
                    };
                    if !self.secondary_feeds_current_for_selection() {
                        self.clear_secondary_feeds();
                    }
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
    let rows = symbols
        .iter()
        .map(|symbol| crate::tui::model::WatchlistTableRow {
            symbol: format_symbol(&symbol.symbol),
            last: "--".to_string(),
            change: "--".to_string(),
            change_rate: "--".to_string(),
            snapshot_source: "pending".to_string(),
            min3: "-".to_string(),
            min15: "-".to_string(),
            min60: "-".to_string(),
            errors: "waiting".to_string(),
            live_state: crate::tui::model::LiveRowState::Pending,
        })
        .collect::<Vec<_>>();
    let details = symbols
        .iter()
        .map(|symbol| crate::tui::model::SelectedSymbolDetail {
            symbol: format_symbol(&symbol.symbol),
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
    watchlist: &'a crate::WatchlistView,
    requested_group: Option<&str>,
) -> Vec<&'a WatchlistSymbolView> {
    let mut symbols = Vec::new();
    for group in &watchlist.groups {
        if group_matches(group, requested_group) {
            symbols.extend(group.symbols.iter());
        }
    }
    symbols.sort_by_key(|symbol| format_symbol(&symbol.symbol));
    symbols.dedup_by(|a, b| a.symbol == b.symbol);
    symbols
}

fn group_matches(group: &WatchlistGroupView, requested_group: Option<&str>) -> bool {
    requested_group.is_none_or(|requested| group.name == requested)
}

fn pending_empty_message(
    watchlist: &crate::WatchlistView,
    requested_group: Option<&str>,
) -> Option<String> {
    if let Some(group) = requested_group {
        if membership_symbols(watchlist, requested_group).is_empty() {
            return Some(format!(
                "Watchlist group has no symbols or was not found: {group}"
            ));
        }
    }
    if watchlist.total_symbols == 0 {
        Some("No watchlist symbols available".to_string())
    } else {
        None
    }
}

fn format_symbol(security: &crate::Security) -> String {
    let market = match &security.market {
        Market::Us => "US".to_string(),
        Market::Hk => "HK".to_string(),
        Market::Cn => "CN".to_string(),
        Market::Unknown(value) => value.clone(),
    };
    format!("{market}.{}", security.code)
}
