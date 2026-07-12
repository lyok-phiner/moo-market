use super::{
    data_integrity::{DataIntegrity, DataIntegritySnapshot},
    input::map_key_event,
    ipc::{TuiIpcClient, TuiLiveUpdates},
    live_diagnostics::{LiveEventDiagnostics, LiveEventDiagnosticsSnapshot},
    model::{
        GroupPickerState, LoadedViewModel, MainPanelFocus, SelectedSymbolDetail,
        TuiSecondaryFeedDetail, WatchlistContext, WatchlistFocus,
    },
    period_rank::{PeriodRankPanelState, PeriodRankWorkflow, RankMovement, RANK_REFRESH_INTERVAL},
    preferences::{TuiUiPreferences, CURRENT_TUI_PREFS_VERSION},
    price_flash::{PriceFlashDirection, PriceFlashState},
    relative_strength::RelativeStrengthFeatureState,
    render,
    status_arbitration::{StatusArbitrator, UiMessageSeverity, UiMessageSource, UiStatusDurations},
    theme::{ThemeState, TuiTheme},
    theme_feedback::ThemeFeedback,
    watchlist_mutation::{
        PendingWatchlistMutation, RequestIdAllocator, WatchlistMutationCommand,
        WatchlistMutationOutcome,
    },
};
use crossterm::event::{self, Event};
use ratatui::{backend::Backend, Terminal};
use std::time::{Duration, Instant};
const SECONDARY_FEED_REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const LIVE_UPDATE_POLL_INTERVAL: Duration = Duration::from_millis(100);
#[path = "app_actions.rs"]
mod app_actions;
#[path = "app_filter.rs"]
mod app_filter;
#[path = "app_group_picker.rs"]
mod app_group_picker;
#[path = "app_live.rs"]
mod app_live;
#[path = "app_rank.rs"]
mod app_rank;
#[path = "app_reload.rs"]
mod app_reload;
#[path = "app_status.rs"]
mod app_status;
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
    watchlist_context: WatchlistContext,
    current_group: Option<String>,
    group_picker: Option<GroupPickerState>,
    state: ScreenState,
    filter_query: Option<String>,
    filter_input: Option<String>,
    secondary_feeds: Option<TuiSecondaryFeedDetail>,
    secondary_feeds_security: Option<crate::Security>,
    secondary_feed_next_refresh_at: Option<Instant>,
    live_updates: Option<TuiLiveUpdates>,
    live_event_diagnostics: LiveEventDiagnostics,
    data_integrity: DataIntegrity,
    price_flash: PriceFlashState,
    period_rank: PeriodRankWorkflow,
    period_rank_next_refresh_at: Option<Instant>,
    period_rank_selection: Option<crate::Security>,
    period_rank_selection_index: Option<usize>,
    period_rank_refresh_in_flight: bool,
    main_panel_focus: MainPanelFocus,
    core_symbols: Vec<crate::Security>,
    core_quotes:
        std::collections::HashMap<crate::Security, crate::tui::core_symbols::CoreSymbolQuoteView>,
    theme_state: ThemeState,
    theme_feedback: Option<ThemeFeedback>,
    relative_strength: RelativeStrengthFeatureState,
    wl_pending: Option<PendingWatchlistMutation>,
    wl_rx: ::std::sync::mpsc::Receiver<WatchlistMutationOutcome>,
    wl_cmd_tx: ::std::sync::mpsc::Sender<WatchlistMutationCommand>,
    wl_allocator: RequestIdAllocator,
    status_arb: StatusArbitrator,
}
impl App {
    pub fn new(client: TuiIpcClient) -> Self {
        Self::with_theme(client, crate::config::ThemeName::HighContrast)
    }
    pub fn with_theme(client: TuiIpcClient, theme_name: crate::config::ThemeName) -> Self {
        Self::with_theme_and_rs_benchmark(
            client,
            theme_name,
            crate::tui::relative_strength::RelativeStrengthConfig::default().benchmark,
        )
    }
    pub fn with_theme_and_rs_benchmark(
        client: TuiIpcClient,
        theme_name: crate::config::ThemeName,
        benchmark: crate::Security,
    ) -> Self {
        Self::with_theme_benchmark_timeout(
            client,
            theme_name,
            benchmark,
            std::time::Duration::from_millis(10_000),
        )
    }
    pub fn with_theme_benchmark_timeout(
        client: TuiIpcClient,
        theme_name: crate::config::ThemeName,
        benchmark: crate::Security,
        request_timeout: std::time::Duration,
    ) -> Self {
        let (wl_tx, wl_rx) = ::std::sync::mpsc::channel();
        let wl_cmd_tx =
            crate::tui::watchlist_mutation::start_mutation_worker(wl_tx, request_timeout);
        Self {
            client,
            show_status: false,
            show_help: false,
            watchlist_context: WatchlistContext::default(),
            current_group: None,
            group_picker: None,
            state: ScreenState::Loading,
            filter_query: None,
            filter_input: None,
            secondary_feeds: None,
            secondary_feeds_security: None,
            secondary_feed_next_refresh_at: None,
            live_updates: None,
            live_event_diagnostics: LiveEventDiagnostics::default(),
            data_integrity: DataIntegrity::default(),
            price_flash: PriceFlashState::default(),
            period_rank: PeriodRankWorkflow::default(),
            period_rank_next_refresh_at: None,
            period_rank_selection: None,
            period_rank_selection_index: None,
            period_rank_refresh_in_flight: false,
            main_panel_focus: MainPanelFocus::Watchlist,
            core_symbols: Vec::new(),
            core_quotes: std::collections::HashMap::new(),
            theme_state: ThemeState::new(theme_name),
            theme_feedback: None,
            relative_strength: RelativeStrengthFeatureState::new(benchmark),
            wl_pending: None,
            wl_cmd_tx,
            wl_rx,
            wl_allocator: RequestIdAllocator::new(2001),
            status_arb: StatusArbitrator::new(UiStatusDurations::default()),
        }
    }
    pub fn theme(&self) -> &'static TuiTheme {
        self.theme_state.theme
    }
    pub fn configured_theme_name(&self) -> crate::config::ThemeName {
        self.theme_state.configured
    }
    pub fn active_theme_name(&self) -> crate::config::ThemeName {
        self.theme_state.active
    }
    pub fn cycle_theme(&mut self) {
        self.theme_state.cycle();
        self.theme_feedback = Some(ThemeFeedback::new(format!(
            "Theme: {}",
            self.theme_state.active.as_str()
        )));
    }
    pub fn theme_feedback(&self) -> Option<&str> {
        self.theme_feedback
            .as_ref()
            .and_then(ThemeFeedback::visible_message)
    }
    pub fn price_flash_direction(&self, symbol: &str, now: Instant) -> Option<PriceFlashDirection> {
        self.price_flash.direction_for(symbol, now)
    }
    pub fn main_panel_focus(&self) -> MainPanelFocus {
        self.main_panel_focus
    }
    pub fn core_symbols(&self) -> &[crate::Security] {
        &self.core_symbols
    }
    pub fn core_quote(
        &self,
        security: &crate::Security,
    ) -> Option<&crate::tui::core_symbols::CoreSymbolQuoteView> {
        self.core_quotes.get(security)
    }
    /// Populate core symbol list from daemon diagnostics.
    /// Retains existing quote views for symbols that remain configured.
    pub fn set_core_symbols(&mut self, symbols: Vec<crate::Security>) {
        let mut old_quotes = std::mem::take(&mut self.core_quotes);
        self.core_symbols = symbols;
        for sym in &self.core_symbols {
            let view = old_quotes
                .remove(sym)
                .unwrap_or_else(|| crate::tui::core_symbols::CoreSymbolQuoteView::pending(sym));
            self.core_quotes.insert(sym.clone(), view);
        }
    }
    /// Fetch cached daemon BasicQuote views for core symbols (one-shot).
    /// This populates the panel immediately so it does not wait for the next push event.
    pub fn refresh_core_quotes(&mut self) {
        for security in self.core_symbols.clone() {
            match self.client.load_cached_symbol_view(security) {
                Ok(view) => {
                    self.update_core_quote(&view);
                }
                Err(err) => {
                    tracing::warn!(?err, "failed to fetch cached core symbol view");
                }
            }
        }
    }
    pub fn data_integrity_snapshot(&self) -> DataIntegritySnapshot {
        self.data_integrity.snapshot()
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
        // Diagnostics are hidden on startup; `s` toggles them on demand.
        self.show_status = false;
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
        self.refresh_period_rank_now();
    }
    pub fn run<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> ::std::io::Result<()> {
        self.load_initial();
        loop {
            self.sync_status_to_last_error(Instant::now());
            self.drain_live_updates();
            terminal.draw(|frame| render::draw(frame, self))?;
            let poll_timeout = self.main_poll_timeout_at(Instant::now());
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
            self.drain_live_updates();
            self.auto_refresh_secondary_feeds_if_due();
            self.refresh_period_rank_if_due();
        }
    }
    pub fn show_status(&self) -> bool {
        self.show_status
    }
    pub fn show_help(&self) -> bool {
        self.show_help
    }
    pub fn selected(&self) -> usize {
        self.watchlist_context.selected_index()
    }
    pub fn active_watchlist_focus(&self) -> WatchlistFocus {
        self.watchlist_context.active_focus()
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
    pub fn live_event_diagnostics_snapshot(&self) -> LiveEventDiagnosticsSnapshot {
        self.live_event_diagnostics.snapshot_at(Instant::now())
    }
    pub fn live_session_health(&self) -> crate::tui::live_diagnostics::LiveSessionHealth {
        self.live_event_diagnostics_snapshot().health
    }
    pub fn drain_live_updates_for_probe(&mut self) -> bool {
        self.drain_live_updates()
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
    pub(super) fn main_poll_timeout_at(&self, now: Instant) -> Duration {
        self.secondary_feed_poll_timeout_at(now)
            .min(LIVE_UPDATE_POLL_INTERVAL)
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
        self.current_detail().and_then(Self::security_from_detail)
    }
    pub(super) fn selected_security_and_display(&self) -> Option<(crate::Security, String)> {
        self.current_detail().and_then(|detail| {
            Self::security_from_detail(detail).map(|security| (security, detail.symbol.clone()))
        })
    }
    fn security_from_detail(detail: &SelectedSymbolDetail) -> Option<crate::Security> {
        let (market, code) = detail.symbol.split_once('.')?;
        let market = match market {
            "US" => crate::Market::Us,
            "HK" => crate::Market::Hk,
            "CN" => crate::Market::Cn,
            other => crate::Market::Unknown(other.to_string()),
        };
        Some(crate::Security::new(market, code))
    }
}
#[cfg(test)]
#[path = "app_group_picker_tests.rs"]
mod app_group_picker_tests;
#[cfg(test)]
#[path = "app_live_tests.rs"]
mod app_live_tests;
#[cfg(test)]
#[path = "app_load_tests.rs"]
mod app_load_tests;
#[cfg(test)]
#[path = "app_rank_tests.rs"]
mod app_rank_tests;
#[cfg(test)]
#[path = "app_selection_tests.rs"]
mod app_selection_tests;
#[cfg(test)]
#[path = "app_status_help_tests.rs"]
mod app_status_help_tests;
#[cfg(test)]
#[path = "app_test_fixtures.rs"]
mod app_test_fixtures;
