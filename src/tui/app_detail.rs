use std::sync::mpsc;

use crate::{
    api::IndustryDetailResult,
    tui::model::{IndustryDetailFocus, IndustryDetailLoadState, IndustryDetailPageState, TuiPage},
};

use super::App;

#[derive(Debug, Clone)]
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
) {
    std::thread::spawn(move || {
        let event =
            match crate::tui::ipc_us_industry::load_industry_detail(&socket, industry_code.clone())
            {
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
    pub(super) fn open_industry_detail(&mut self) {
        let code = match self.selected_industry_code.clone() {
            Some(c) => c,
            None => return,
        };
        let name = self
            .industry_selected_entry()
            .map(|e| e.plate_name.clone())
            .unwrap_or_else(|| code.clone());
        let logical_index = self.industry_selected_index();
        let origin_focus = self.main_panel_focus;

        self.detail_request_generation += 1;
        let generation = self.detail_request_generation;

        self.industry_detail = Some(IndustryDetailPageState {
            industry_code: code.clone(),
            industry_name: name,
            load_state: IndustryDetailLoadState::Loading,
            request_generation: generation,
            origin_focus,
            origin_selected_code: Some(code.clone()),
            origin_logical_index: logical_index,
            detail_focus: IndustryDetailFocus::default(),
            selected_constituent_code: None,
            selected_constituent_index: None,
            constituent_scroll_offset: 0,
        });
        self.page = TuiPage::IndustryDetail;

        let socket = self.client.socket_path().to_string();
        let gen = generation;
        let code_for_thread = code.clone();
        start_detail_worker(self.detail_tx.clone(), socket, code_for_thread, gen);
    }

    pub(super) fn drain_industry_detail_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.detail_rx.try_recv() {
            let is_current = self.page == TuiPage::IndustryDetail;
            match event {
                IndustryDetailEvent::Loaded {
                    generation,
                    industry_code,
                    result,
                } => {
                    let accept = is_current
                        && self.industry_detail.as_ref().is_some_and(|state| {
                            state.request_generation == generation
                                && state.industry_code == industry_code
                        });
                    if accept {
                        if let Some(state) = &mut self.industry_detail {
                            let visible = self.industry_constituent_visible_rows.get().max(1);
                            state.replace_result(result, visible);
                        }
                        changed = true;
                    } else {
                        eprintln!(
                            "industry_detail discard_reason={} generation={} code={}",
                            if !is_current {
                                "page_closed"
                            } else {
                                "stale_generation"
                            },
                            generation,
                            industry_code,
                        );
                    }
                }
                IndustryDetailEvent::Failed {
                    generation,
                    industry_code,
                    error,
                } => {
                    let accept = is_current
                        && self.industry_detail.as_ref().is_some_and(|state| {
                            state.request_generation == generation
                                && state.industry_code == industry_code
                        });
                    if accept {
                        if let Some(state) = &mut self.industry_detail {
                            state.load_state = IndustryDetailLoadState::Error(error);
                            state.selected_constituent_code = None;
                            state.selected_constituent_index = None;
                            state.constituent_scroll_offset = 0;
                        }
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    pub(super) fn toggle_detail_focus(&mut self) {
        if let Some(state) = &mut self.industry_detail {
            state.detail_focus = match state.detail_focus {
                IndustryDetailFocus::TopMovers => IndustryDetailFocus::Constituents,
                IndustryDetailFocus::Constituents => IndustryDetailFocus::TopMovers,
            };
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
            if let Some(ref restore_code) = code {
                if entries.iter().any(|e| e.plate.code == *restore_code) {
                    self.selected_industry_code = code;
                } else if let Some(idx) = index {
                    let clamped = idx.min(entries.len().saturating_sub(1));
                    self.selected_industry_code =
                        entries.get(clamped).map(|e| e.plate.code.clone());
                } else if let Some(first) = entries.first() {
                    self.selected_industry_code = Some(first.plate.code.clone());
                }
            } else {
                self.selected_industry_code = None;
            }
        }
    }

    pub fn industry_detail_state(&self) -> Option<&IndustryDetailPageState> {
        self.industry_detail.as_ref()
    }
}
