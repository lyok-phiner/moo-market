use super::{App, ScreenState};
use crate::tui::{
    data_integrity::DataIntegritySnapshot,
    model::{DetailScroll, LoadedViewModel, MainPanelFocus, WatchlistFocus},
    price_flash::PriceFlashDirection,
    relative_strength::{BenchmarkSource, BenchmarkValidationStatus, ResolvedBenchmark},
    theme::TuiTheme,
};
use std::time::Instant;

// This private implementation sibling deliberately contains only the approved
// generic, observational App presentation getters. It owns no state and exposes
// no alternate App view or mutation path; callers retain the inherent App API.
impl App {
    pub fn theme(&self) -> &'static TuiTheme {
        crate::tui::theme::active_theme()
    }

    pub fn price_flash_direction(&self, symbol: &str, now: Instant) -> Option<PriceFlashDirection> {
        self.price_flash.direction_for(symbol, now)
    }

    /// Resolve the Watchlist benchmark from the authoritative RS configuration.
    /// The renderer receives only this derived value and never reads persistence
    /// or configuration sources directly.
    pub(crate) fn runtime_app_id(&self) -> u64 {
        self.app_id
    }

    pub(crate) fn runtime_session_id(&self) -> u64 {
        self.live_session_generation
    }

    pub(crate) fn relative_strength_feature_state_id(&self) -> u64 {
        self.relative_strength.feature_state_id()
    }

    pub(crate) fn engine_id_for_subject(&self, subject: &crate::Security) -> u64 {
        self.relative_strength.engine_id_for_subject(subject)
    }

    pub(crate) fn engine_benchmark_for_subject(&self, subject: &crate::Security) -> Option<String> {
        self.relative_strength
            .engine_benchmark_for_subject(subject)
            .map(crate::api::helpers::format_symbol)
    }

    pub fn watchlist_benchmark(&self, subject: &crate::Security) -> Option<ResolvedBenchmark> {
        let config = self.benchmark_config.as_ref().cloned().unwrap_or_default();
        let subject_key = crate::tui::relative_strength::security_key(subject);
        match &self.benchmark_validation_status {
            BenchmarkValidationStatus::Invalid { errors, .. }
                if errors.iter().any(|error| error.subject_key == subject_key) =>
            {
                return None;
            }
            BenchmarkValidationStatus::WaitingForMembership { .. }
                if config.overrides.contains_key(&subject_key) =>
            {
                return None;
            }
            _ => {}
        }
        let (benchmark, source) = config.resolve(subject);
        Some(ResolvedBenchmark {
            subject: subject.clone(),
            benchmark,
            source,
        })
    }

    pub fn watchlist_benchmark_style(&self, source: BenchmarkSource) -> ratatui::style::Style {
        match source {
            BenchmarkSource::Default => self.theme().text_style(crate::tui::theme::TextRole::Muted),
            BenchmarkSource::Explicit => self
                .theme()
                .text_style(crate::tui::theme::TextRole::Primary)
                .add_modifier(ratatui::style::Modifier::BOLD),
        }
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

    pub fn data_integrity_snapshot(&self) -> DataIntegritySnapshot {
        self.data_integrity.snapshot()
    }

    pub fn show_status(&self) -> bool {
        self.show_status
    }

    pub fn show_detail(&self) -> bool {
        self.show_detail
    }

    pub fn show_help(&self) -> bool {
        self.show_help
    }

    pub fn detail_scroll(&self) -> DetailScroll {
        self.detail_scroll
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

    pub fn current_group(&self) -> Option<&str> {
        self.current_group.as_deref()
    }

    pub fn current_group_label(&self) -> &str {
        self.current_group.as_deref().unwrap_or("All")
    }

    pub fn visible_watchlist_focus(&self) -> crate::tui::model::VisibleWatchlistFocus {
        self.visible_watchlist_focus
    }

    pub fn visible_group_index(&self) -> usize {
        self.visible_group_index
    }

    pub fn visible_group_scroll_offset(&self) -> usize {
        self.visible_group_scroll_offset
    }

    pub fn visible_group_items(&self) -> &[crate::tui::model::GroupPickerItem] {
        self.group_picker
            .as_ref()
            .map_or(&[], |picker| picker.items.as_slice())
    }
}
