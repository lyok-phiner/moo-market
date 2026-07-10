use super::{App, ScreenState};
use crate::tui::{
    ipc::TuiLoadResult,
    model::{build_group_picker, build_loaded_model},
};

impl App {
    pub fn reload(&mut self) {
        self.reload_for_group(self.current_group.clone());
    }

    pub fn reload_for_group(&mut self, requested_group: Option<String>) {
        let result = self.client.load_watchlist(requested_group.clone());
        self.apply_load_result(result, requested_group);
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
                if model.rows.is_empty() {
                    self.selected = 0;
                } else {
                    self.selected = self.selected.min(model.rows.len().saturating_sub(1));
                }
                self.current_group = requested_group;

                // Build group picker from loaded groups data
                let picker = build_group_picker(load.groups.as_ref(), load.groups_error.as_deref());
                self.group_picker = Some(picker);

                self.state = ScreenState::Loaded {
                    model,
                    last_error: None,
                };

                // Reapply filter to fresh data
                self.clamp_selection_to_filtered();
                if !self.secondary_feeds_current_for_selection() {
                    self.clear_secondary_feeds();
                }
            }
            Err(message) => {
                if let Some(model) = previous_loaded {
                    if model.rows.is_empty() {
                        self.selected = 0;
                    } else {
                        self.selected = self.selected.min(model.rows.len().saturating_sub(1));
                    }
                    self.state = ScreenState::Loaded {
                        model,
                        last_error: Some(message),
                    };
                    if !self.secondary_feeds_current_for_selection() {
                        self.clear_secondary_feeds();
                    }
                } else {
                    self.selected = 0;
                    self.state = ScreenState::Error { message };
                }
            }
        }
    }
}
