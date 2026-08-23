use super::{App, ScreenState};
use crate::tui::{
    data_integrity::DataIntegritySnapshot,
    model::{DetailScroll, LoadedViewModel, MainPanelFocus, WatchlistFocus},
    price_flash::PriceFlashDirection,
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

    pub fn price_flash_direction(
        &self,
        security: &moo::Security,
        now: Instant,
    ) -> Option<PriceFlashDirection> {
        self.price_flash.direction_for(security, now)
    }

    #[allow(dead_code)]
    pub(crate) fn runtime_app_id(&self) -> u64 {
        self.app_id
    }

    #[allow(dead_code)]
    pub(crate) fn runtime_session_id(&self) -> u64 {
        self.live_session_generation
    }

    /// P194: is the daemon-owned static metadata current? `None` status (e.g.
    /// during initial load) is treated as not stale. Source of truth is the
    /// daemon `DaemonStatus.static_metadata_stale`, never a TUI heuristic.
    pub fn static_metadata_stale(&self) -> bool {
        self.daemon_status
            .as_ref()
            .is_some_and(|status| status.static_metadata_stale)
    }

    /// P195 — whether the daemon reports L2 persistence is currently not healthy
    /// (`PersistFailed`). Orthogonal to `static_metadata_stale`.
    ///
    /// SBAR-003 review: retained — consumed by `app_stale_visibility_tests`
    /// (persistence-state propagation proofs) alongside
    /// `static_metadata_persistence_diag()` (diagnostics band).
    pub fn static_metadata_persist_failed(&self) -> bool {
        self.daemon_status
            .as_ref()
            .is_some_and(|s| !s.static_metadata_persistence.healthy)
    }

    /// P195 — compact persistence diagnostics for the diagnostics/status view.
    /// Exposes runtime + persisted revision + health + safe error category.
    pub fn static_metadata_persistence_diag(&self) -> String {
        let Some(status) = self.daemon_status.as_ref() else {
            return String::new();
        };
        let p = &status.static_metadata_persistence;
        let persisted = p
            .persisted_revision
            .map_or_else(|| "unknown".to_string(), |r| r.to_string());
        if p.healthy {
            format!(
                " | persist=Healthy runtime_rev={} persisted_rev={}",
                p.runtime_revision, persisted
            )
        } else {
            format!(
                " | persist=PersistFailed runtime_rev={} persisted_rev={} last_error={}",
                p.runtime_revision,
                persisted,
                p.failure_kind.as_deref().unwrap_or("unknown")
            )
        }
    }

    pub fn rs_benchmark(&self) -> &str {
        self.rs_policy.default.as_str()
    }

    pub fn main_panel_focus(&self) -> MainPanelFocus {
        self.main_panel_focus
    }

    pub fn core_symbols(&self) -> &[moo::Security] {
        &self.core_symbols
    }

    pub fn core_quote(
        &self,
        security: &moo::Security,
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
        self.current_group.as_deref().unwrap_or("No custom groups")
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
