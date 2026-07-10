use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};
use ratatui::{backend::Backend, Terminal};

use super::{
    input::map_key_event,
    ipc::TuiIpcClient,
    model::{GroupPickerState, LoadedViewModel, TuiSecondaryFeedDetail},
    preferences::{TuiUiPreferences, CURRENT_TUI_PREFS_VERSION},
    render,
};

const SECONDARY_FEED_REFRESH_INTERVAL: Duration = Duration::from_secs(1);

#[path = "app_actions.rs"]
mod app_actions;
#[path = "app_filter.rs"]
mod app_filter;
#[path = "app_group_picker.rs"]
mod app_group_picker;
#[path = "app_reload.rs"]
mod app_reload;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenState {
    Loading,
    Loaded {
        model: LoadedViewModel,
        last_error: Option<String>,
    },
    Error {
        message: String,
    },
}

pub struct App {
    client: TuiIpcClient,
    show_status: bool,
    show_help: bool,
    selected: usize,
    current_group: Option<String>,
    group_picker: Option<GroupPickerState>,
    state: ScreenState,
    filter_query: Option<String>,
    filter_input: Option<String>,
    secondary_feeds: Option<TuiSecondaryFeedDetail>,
    secondary_feeds_security: Option<crate::Security>,
    secondary_feed_next_refresh_at: Option<Instant>,
}

impl App {
    pub fn new(client: TuiIpcClient) -> Self {
        Self {
            client,
            show_status: false,
            show_help: false,
            selected: 0,
            current_group: None,
            group_picker: None,
            state: ScreenState::Loading,
            filter_query: None,
            filter_input: None,
            secondary_feeds: None,
            secondary_feeds_security: None,
            secondary_feed_next_refresh_at: None,
        }
    }

    /// Set the initial current group before the first load.
    /// Must be called before `run()` or `load_initial()`.
    pub fn set_initial_group(&mut self, group: Option<String>) {
        self.current_group = group;
    }

    /// Apply preferences to local TUI state before initial load.
    /// `cli_group_override` is `Some` when `--group` or `--all` was used;
    /// if `Some`, it takes precedence over the persisted `last_group`.
    pub fn apply_preferences(
        &mut self,
        prefs: &TuiUiPreferences,
        cli_group_override: Option<Option<String>>,
    ) {
        self.show_status = prefs.show_status;

        // Group precedence: CLI > prefs > default (All = None)
        if let Some(cli_group) = cli_group_override {
            self.current_group = cli_group;
        } else {
            self.current_group = prefs.last_group.clone();
        }

        // Filter query is stored and applied after load via filter_query field
        self.filter_query = prefs.filter_query.clone();
    }

    /// Build a `TuiUiPreferences` from current app state.
    pub fn current_ui_preferences(&self) -> TuiUiPreferences {
        TuiUiPreferences {
            version: CURRENT_TUI_PREFS_VERSION,
            show_status: self.show_status,
            last_group: self.current_group.clone(),
            filter_query: self.filter_query.clone(),
        }
    }

    pub fn load_initial(&mut self) {
        self.reload();
    }

    pub fn run<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> io::Result<()> {
        self.load_initial();
        loop {
            terminal.draw(|frame| render::draw(frame, self))?;
            let poll_timeout = self.secondary_feed_poll_timeout_at(Instant::now());
            if event::poll(poll_timeout)? {
                if let Event::Key(key) = event::read()? {
                    if let Some(action) = map_key_event(
                        key,
                        self.picker_open(),
                        self.show_help,
                        self.filter_input_open(),
                    ) {
                        if self.apply(action) {
                            return Ok(());
                        }
                    }
                }
            }
            self.auto_refresh_secondary_feeds_if_due();
        }
    }

    pub fn show_status(&self) -> bool {
        self.show_status
    }

    pub fn show_help(&self) -> bool {
        self.show_help
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn state(&self) -> &ScreenState {
        &self.state
    }

    pub fn current_model(&self) -> Option<&LoadedViewModel> {
        match &self.state {
            ScreenState::Loaded { model, .. } => Some(model),
            ScreenState::Loading | ScreenState::Error { .. } => None,
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        match &self.state {
            ScreenState::Loaded { last_error, .. } => last_error.as_deref(),
            ScreenState::Loading => None,
            ScreenState::Error { message } => Some(message.as_str()),
        }
    }

    pub fn socket_path(&self) -> &str {
        self.client.socket_path()
    }

    pub fn current_group(&self) -> Option<&str> {
        self.current_group.as_deref()
    }

    pub fn current_group_label(&self) -> &str {
        self.current_group.as_deref().unwrap_or("All")
    }

    pub fn secondary_feeds(&self) -> Option<&TuiSecondaryFeedDetail> {
        self.secondary_feeds.as_ref()
    }

    pub(super) fn clear_secondary_feeds(&mut self) {
        self.secondary_feeds = None;
        self.secondary_feeds_security = None;
        self.secondary_feed_next_refresh_at = None;
    }

    pub(super) fn schedule_next_secondary_feed_refresh_at(&mut self, now: Instant) {
        self.secondary_feed_next_refresh_at = Some(now + SECONDARY_FEED_REFRESH_INTERVAL);
    }

    pub(super) fn secondary_feeds_visible_for_refresh(&self) -> bool {
        self.secondary_feeds.is_some()
            && self.secondary_feeds_current_for_selection()
            && !self.show_help
            && !self.picker_open()
            && !self.filter_input_open()
    }

    pub(super) fn secondary_feeds_due_at(&self, now: Instant) -> bool {
        self.secondary_feeds_visible_for_refresh()
            && self
                .secondary_feed_next_refresh_at
                .is_some_and(|next| now >= next)
    }

    pub(super) fn secondary_feed_poll_timeout_at(&self, now: Instant) -> Duration {
        if !self.secondary_feeds_visible_for_refresh() {
            return SECONDARY_FEED_REFRESH_INTERVAL;
        }
        match self.secondary_feed_next_refresh_at {
            Some(next) => next
                .saturating_duration_since(now)
                .max(Duration::from_millis(1)),
            None => SECONDARY_FEED_REFRESH_INTERVAL,
        }
    }

    pub(super) fn auto_refresh_secondary_feeds_if_due(&mut self) {
        let now = Instant::now();
        if self.secondary_feeds_due_at(now) {
            self.refresh_detail_feeds_at(now);
        }
    }

    #[cfg(test)]
    pub(super) fn secondary_feed_next_refresh_scheduled(&self) -> bool {
        self.secondary_feed_next_refresh_at.is_some()
    }

    pub(super) fn secondary_feeds_current_for_selection(&self) -> bool {
        match (
            &self.secondary_feeds,
            &self.secondary_feeds_security,
            self.selected_security(),
        ) {
            (Some(_), Some(loaded), Some(selected)) => loaded == &selected,
            _ => false,
        }
    }

    pub(super) fn selected_security(&self) -> Option<crate::Security> {
        self.current_model()
            .and_then(|model| model.details.get(self.selected))
            .and_then(|detail| {
                let parts: Vec<&str> = detail.symbol.splitn(2, '.').collect();
                if parts.len() == 2 {
                    let market = match parts[0] {
                        "US" => crate::Market::Us,
                        "HK" => crate::Market::Hk,
                        "CN" => crate::Market::Cn,
                        other => crate::Market::Unknown(other.to_string()),
                    };
                    Some(crate::Security::new(market, parts[1]))
                } else {
                    None
                }
            })
    }

    pub(super) fn selected_security_and_display(&self) -> Option<(crate::Security, String)> {
        self.current_model()
            .and_then(|model| model.details.get(self.selected))
            .and_then(|detail| {
                let parts: Vec<&str> = detail.symbol.splitn(2, '.').collect();
                if parts.len() == 2 {
                    let market = match parts[0] {
                        "US" => crate::Market::Us,
                        "HK" => crate::Market::Hk,
                        "CN" => crate::Market::Cn,
                        other => crate::Market::Unknown(other.to_string()),
                    };
                    Some((
                        crate::Security::new(market, parts[1]),
                        detail.symbol.clone(),
                    ))
                } else {
                    None
                }
            })
    }
}

#[cfg(test)]
#[path = "app_group_picker_tests.rs"]
mod app_group_picker_tests;
#[cfg(test)]
#[path = "app_load_tests.rs"]
mod app_load_tests;
#[cfg(test)]
#[path = "app_selection_tests.rs"]
mod app_selection_tests;
#[cfg(test)]
#[path = "app_status_help_tests.rs"]
mod app_status_help_tests;
#[cfg(test)]
#[path = "app_test_fixtures.rs"]
mod app_test_fixtures;
