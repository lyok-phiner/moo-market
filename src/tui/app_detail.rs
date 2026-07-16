use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::{
    api::IndustryDetailResult,
    tui::model::{
        IndustryDetailFocus, IndustryDetailLoadState, IndustryDetailPageState,
        IndustryDetailRefreshReason, TuiPage,
    },
};

use super::App;

pub(super) const INDUSTRY_DETAIL_REFRESH_INTERVAL: Duration = Duration::from_secs(7);

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub(super) enum IndustryDetailEvent {
    Loaded {
        generation: u64,
        industry_code: String,
        result: IndustryDetailResult,
    },
    Failed {
        generation: u64,
        industry_code: String,
        error: String,
    },
}

pub(super) fn start_detail_worker(
    tx: mpsc::Sender<IndustryDetailEvent>,
    socket: String,
    industry_code: String,
    generation: u64,
    force_refresh: bool,
) {
    std::thread::spawn(move || {
        let event = match crate::tui::ipc_us_industry::load_industry_detail(
            &socket,
            industry_code.clone(),
            force_refresh,
        ) {
            Ok(result) => IndustryDetailEvent::Loaded {
                generation,
                industry_code,
                result,
            },
            Err(error) => IndustryDetailEvent::Failed {
                generation,
                industry_code,
                error,
            },
        };
        let _ = tx.send(event);
    });
}

impl App {
    #[allow(dead_code)]
    pub(super) fn open_industry_detail(&mut self) {
        let Some(selected) = self.selected_industry_for_detail() else {
            return;
        };
        let code = selected.plate.code.clone();
        let name = selected.plate_name.clone();
        let logical_index = self.industry_selected_index();
        let origin_focus = self.main_panel_focus;
        self.page = TuiPage::IndustryDetail;
        let cached = self.industry_detail_last_good.get(&code).cloned();
        let mut detail = IndustryDetailPageState {
            industry_code: code,
            industry_name: name,
            load_state: IndustryDetailLoadState::Loading,
            request_generation: 0,
            origin_focus,
            origin_selected_code: self.selected_industry_code.clone(),
            origin_logical_index: logical_index,
            detail_focus: IndustryDetailFocus::default(),
            selected_gainer_code: None,
            selected_gainer_index: None,
            selected_loser_code: None,
            selected_loser_index: None,
            selected_constituent_code: None,
            selected_constituent_index: None,
            constituent_scroll_offset: 0,
            is_refreshing: false,
            refresh_reason: None,
            last_refresh_started_at: None,
            last_refresh_completed_at: None,
            next_refresh_at: None,
            active_connection_generation: 0,
        };
        if let Some(result) = cached {
            let visible = self.industry_constituent_visible_rows.get().max(1);
            detail.replace_result(result, visible);
        }
        self.industry_detail = Some(detail);
        let force_refresh = self
            .industry_detail
            .as_ref()
            .is_some_and(|state| matches!(state.load_state, IndustryDetailLoadState::Loaded(_)));
        self.start_industry_detail_request(IndustryDetailRefreshReason::Initial, force_refresh);
    }

    pub(super) fn refresh_industry_detail_manual(&mut self) {
        self.start_industry_detail_request(IndustryDetailRefreshReason::Manual, true);
    }

    pub(super) fn refresh_industry_detail_if_due(&mut self) {
        let due = self.page == TuiPage::IndustryDetail
            && self.industry_detail.as_ref().is_some_and(|state| {
                !state.is_refreshing
                    && state
                        .next_refresh_at
                        .is_some_and(|deadline| Instant::now() >= deadline)
            });
        if due {
            self.start_industry_detail_request(IndustryDetailRefreshReason::Automatic, true);
        }
    }

    fn start_industry_detail_request(
        &mut self,
        reason: IndustryDetailRefreshReason,
        force_refresh: bool,
    ) {
        let Some(state) = &mut self.industry_detail else {
            return;
        };
        if self.page != TuiPage::IndustryDetail || state.is_refreshing {
            return;
        }
        self.detail_request_generation = self.detail_request_generation.saturating_add(1);
        let generation = self.detail_request_generation;
        let connection_generation = self
            .daemon_status
            .as_ref()
            .map_or(0, |status| status.opend.generation);
        state.request_generation = generation;
        state.is_refreshing = true;
        state.refresh_reason = Some(reason);
        state.last_refresh_started_at = Some(Instant::now());
        state.next_refresh_at = None;
        state.active_connection_generation = connection_generation;
        start_detail_worker(
            self.detail_tx.clone(),
            self.client.socket_path().to_string(),
            state.industry_code.clone(),
            generation,
            force_refresh,
        );
    }

    pub(super) fn drain_industry_detail_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.detail_rx.try_recv() {
            let (generation, industry_code) = match &event {
                IndustryDetailEvent::Loaded {
                    generation,
                    industry_code,
                    ..
                }
                | IndustryDetailEvent::Failed {
                    generation,
                    industry_code,
                    ..
                } => (*generation, industry_code.as_str()),
            };
            let current_connection_generation = self
                .daemon_status
                .as_ref()
                .map_or(0, |status| status.opend.generation);
            let accept = self.page == TuiPage::IndustryDetail
                && self.industry_detail.as_ref().is_some_and(|state| {
                    state.request_generation == generation
                        && state.industry_code == industry_code
                        && (state.active_connection_generation == 0
                            || current_connection_generation == 0
                            || state.active_connection_generation == current_connection_generation)
                });
            if !accept {
                let current = self.industry_detail.as_ref();
                let discard_reason = if self.page != TuiPage::IndustryDetail {
                    "page_closed"
                } else if current.is_none_or(|state| state.industry_code != industry_code) {
                    "industry_code_mismatch"
                } else if current.is_some_and(|state| state.request_generation != generation) {
                    "generation_mismatch"
                } else {
                    "connection_generation_mismatch"
                };
                tracing::debug!(
                    industry_code,
                    generation,
                    discard_reason,
                    "industry detail event discarded"
                );
                crate::tui::industry_detail_diagnostics::record_discard(
                    self,
                    crate::tui::industry_detail_diagnostics::DiscardEvent {
                        reason: discard_reason,
                        event_industry_code: industry_code,
                        event_generation: generation,
                        current_industry_code: current.map(|state| state.industry_code.as_str()),
                        current_generation: current.map(|state| state.request_generation),
                    },
                );
                continue;
            }
            let now = Instant::now();
            match event {
                IndustryDetailEvent::Loaded { result, .. } => {
                    if !result.stale {
                        self.industry_detail_last_good
                            .insert(result.industry_code.clone(), result.clone());
                    }
                    if let Some(state) = &mut self.industry_detail {
                        let visible = self.industry_constituent_visible_rows.get().max(1);
                        state.replace_result(result, visible);
                        state.is_refreshing = false;
                        state.refresh_reason = None;
                        state.last_refresh_completed_at = Some(now);
                        state.next_refresh_at = Some(now + INDUSTRY_DETAIL_REFRESH_INTERVAL);
                    }
                    changed = true;
                }
                IndustryDetailEvent::Failed { error, .. } => {
                    if let Some(state) = &mut self.industry_detail {
                        state.is_refreshing = false;
                        state.refresh_reason = None;
                        state.last_refresh_completed_at = Some(now);
                        state.next_refresh_at = Some(now + INDUSTRY_DETAIL_REFRESH_INTERVAL);
                        match &mut state.load_state {
                            IndustryDetailLoadState::Loaded(result) => {
                                result.stale = true;
                                result.refresh_error = Some(bounded_refresh_error(&error));
                            }
                            IndustryDetailLoadState::Loading
                            | IndustryDetailLoadState::Error(_) => {
                                state.load_state = IndustryDetailLoadState::Error(error);
                                state.selected_gainer_code = None;
                                state.selected_gainer_index = None;
                                state.selected_loser_code = None;
                                state.selected_loser_index = None;
                                state.selected_constituent_code = None;
                                state.selected_constituent_index = None;
                                state.constituent_scroll_offset = 0;
                            }
                        }
                    }
                    changed = true;
                }
            }
        }
        changed
    }

    pub(super) fn handle_industry_detail_reconnect(&mut self) {
        let Some(state) = &mut self.industry_detail else {
            return;
        };
        if self.page != TuiPage::IndustryDetail {
            return;
        }
        if state.is_refreshing {
            state.is_refreshing = false;
            state.refresh_reason = None;
            state.next_refresh_at = Some(Instant::now());
        }
    }

    pub(super) fn toggle_detail_focus(&mut self) {
        if let Some(state) = &mut self.industry_detail {
            state.detail_focus = match state.detail_focus {
                IndustryDetailFocus::Gainers => IndustryDetailFocus::Losers,
                IndustryDetailFocus::Losers => IndustryDetailFocus::Constituents,
                IndustryDetailFocus::Constituents => IndustryDetailFocus::Gainers,
            };
        }
    }

    pub(super) fn move_gainer_selection(&mut self, delta: isize) {
        if let Some(state) = &mut self.industry_detail {
            state.move_gainer_selection(delta);
        }
    }

    pub(super) fn move_loser_selection(&mut self, delta: isize) {
        if let Some(state) = &mut self.industry_detail {
            state.move_loser_selection(delta);
        }
    }

    pub(super) fn move_constituent_selection(&mut self, delta: isize) {
        let visible = self.industry_constituent_visible_rows.get().max(1);
        if let Some(state) = &mut self.industry_detail {
            state.move_constituent_selection(delta, visible);
        }
    }

    pub(super) fn page_constituent_selection(&mut self, direction: isize) {
        let visible = self.industry_constituent_visible_rows.get().max(1);
        if let Some(state) = &mut self.industry_detail {
            state.move_constituent_selection(direction * visible as isize, visible);
        }
    }

    pub(super) fn restore_dashboard_from_detail(&mut self) {
        if self.page != TuiPage::IndustryDetail {
            return;
        }
        let origin = self.industry_detail.take().map(|state| {
            (
                state.origin_focus,
                state.origin_selected_code,
                state.origin_logical_index,
            )
        });
        self.page = TuiPage::Dashboard;
        if let Some((focus, code, index)) = origin {
            self.main_panel_focus = focus;
            let entries = self.flattened_industry_entries();
            self.selected_industry_code = code
                .filter(|restore_code| {
                    entries
                        .iter()
                        .any(|entry| entry.plate.code == *restore_code)
                })
                .or_else(|| {
                    index.and_then(|index| {
                        let clamped = index.min(entries.len().saturating_sub(1));
                        entries.get(clamped).map(|entry| entry.plate.code.clone())
                    })
                })
                .or_else(|| entries.first().map(|entry| entry.plate.code.clone()));
        }
        crate::tui::industry_detail_diagnostics::record_restore(self);
    }

    pub fn industry_detail_state(&self) -> Option<&IndustryDetailPageState> {
        self.industry_detail.as_ref()
    }
}

fn bounded_refresh_error(error: &str) -> String {
    const MAX: usize = 160;
    error.chars().take(MAX).collect()
}
