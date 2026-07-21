use std::sync::mpsc;

use crate::{
    api::GetSnapshotResult,
    tui::model::{StockDetailLoadState, StockDetailOrigin, StockDetailPageState, TuiPage},
    Security,
};

use super::{App, MainPanelFocus};

#[derive(Debug, Clone)]
pub(super) enum StockDetailEvent {
    Loaded {
        generation: u64,
        security: Security,
        result: Box<GetSnapshotResult>,
    },
    Failed {
        generation: u64,
        security: Security,
        error: String,
    },
}

fn start_worker(
    tx: mpsc::Sender<StockDetailEvent>,
    client: crate::tui::ipc::TuiIpcClient,
    security: Security,
    generation: u64,
) {
    std::thread::spawn(move || {
        let event = match client.load_stock_snapshot(security.clone()) {
            Ok(result) => StockDetailEvent::Loaded {
                generation,
                security,
                result: Box::new(result),
            },
            Err(error) => StockDetailEvent::Failed {
                generation,
                security,
                error,
            },
        };
        let _ = tx.send(event);
    });
}

impl App {
    pub(super) fn open_stock_detail_from_current_selection(&mut self) {
        let selected = match self.page {
            TuiPage::Dashboard => self.stock_selection_from_dashboard(),
            TuiPage::StockDetail => None,
        };
        let Some((security, name, origin)) = selected else {
            return;
        };
        self.stock_detail_generation = self.stock_detail_generation.saturating_add(1);
        let generation = self.stock_detail_generation;
        let connection_generation = self
            .daemon_status
            .as_ref()
            .map_or(0, |status| status.opend.generation);
        self.page = TuiPage::StockDetail;
        self.stock_detail = Some(StockDetailPageState {
            display_symbol: crate::api::helpers::format_symbol(&security),
            display_name: name,
            security: security.clone(),
            load_state: StockDetailLoadState::Loading,
            request_generation: generation,
            active_connection_generation: connection_generation,
            origin,
        });
        start_worker(
            self.stock_detail_tx.clone(),
            self.client.clone(),
            security.clone(),
            generation,
        );
    }

    fn stock_selection_from_dashboard(&self) -> Option<(Security, String, StockDetailOrigin)> {
        match self.main_panel_focus {
            MainPanelFocus::Watchlist => {
                let index = self.selected();
                let row = self.visible_rows().get(index)?.clone();
                let name = self
                    .current_model()
                    .and_then(|model| model.details.get(index))
                    .map(|detail| detail.name.clone())
                    .unwrap_or_else(|| row.symbol.clone());
                Some((
                    row.security.clone(),
                    name,
                    StockDetailOrigin::Watchlist {
                        group: self.current_group.clone(),
                        security: row.security,
                        index,
                        scroll_offset: self.detail_scroll.offset,
                    },
                ))
            }
            MainPanelFocus::PeriodRank => {
                let index = self.period_rank_selection_index?;
                let entry = self.period_rank().result()?.entries.get(index)?;
                Some((
                    entry.security.clone(),
                    entry.name.clone(),
                    StockDetailOrigin::PeriodRank {
                        security: entry.security.clone(),
                        index,
                    },
                ))
            }
            MainPanelFocus::EtfBenchmark => {
                let unified = self.etf_market.unified();
                let index = self.etf_market.selected_index().unwrap_or(0);
                let row = unified.get(index)?;
                let name = row.name.clone();
                Some((
                    row.security.clone(),
                    name,
                    StockDetailOrigin::EtfBenchmark {
                        security: row.security.clone(),
                        index,
                    },
                ))
            }
            MainPanelFocus::Industry | MainPanelFocus::DetailPanel => None,
        }
    }

    pub(super) fn restore_stock_detail_origin(&mut self) {
        if self.page != TuiPage::StockDetail {
            return;
        }
        let Some(state) = self.stock_detail.take() else {
            self.page = TuiPage::Dashboard;
            return;
        };
        match state.origin {
            StockDetailOrigin::Watchlist {
                group,
                security,
                index,
                scroll_offset,
            } => {
                self.page = TuiPage::Dashboard;
                self.main_panel_focus = MainPanelFocus::Watchlist;
                self.current_group = group;
                let rows = self.visible_rows();
                let resolved = rows
                    .iter()
                    .position(|row| row.security == security)
                    .or_else(|| (!rows.is_empty()).then(|| index.min(rows.len() - 1)));
                if let Some(index) = resolved {
                    self.watchlist_context.move_active_to(index, rows.len());
                }
                self.detail_scroll.offset = scroll_offset;
                self.clamp_detail_scroll();
            }
            StockDetailOrigin::PeriodRank { security, index } => {
                self.page = TuiPage::Dashboard;
                self.main_panel_focus = MainPanelFocus::PeriodRank;
                let (resolved, resolved_security) = {
                    let entries = self
                        .period_rank()
                        .result()
                        .map(|result| result.entries.as_slice())
                        .unwrap_or_default();
                    let resolved = entries
                        .iter()
                        .position(|entry| entry.security == security)
                        .or_else(|| (!entries.is_empty()).then(|| index.min(entries.len() - 1)));
                    let resolved_security = resolved
                        .and_then(|index| entries.get(index).map(|entry| entry.security.clone()));
                    (resolved, resolved_security)
                };
                self.period_rank_selection_index = resolved;
                self.period_rank_selection = resolved_security;
            }
            StockDetailOrigin::EtfBenchmark { security, index } => {
                self.page = TuiPage::Dashboard;
                self.main_panel_focus = MainPanelFocus::EtfBenchmark;
                let unified = self.etf_market.unified();
                let resolved = unified
                    .iter()
                    .position(|row| row.security == security)
                    .or_else(|| (!unified.is_empty()).then(|| index.min(unified.len() - 1)));
                self.etf_market.selected_index = resolved;
            }
        }
    }

    pub(super) fn drain_stock_detail_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.stock_detail_rx.try_recv() {
            let (generation, security) = match &event {
                StockDetailEvent::Loaded {
                    generation,
                    security,
                    ..
                }
                | StockDetailEvent::Failed {
                    generation,
                    security,
                    ..
                } => (*generation, security),
            };
            let connection_generation = self
                .daemon_status
                .as_ref()
                .map_or(0, |status| status.opend.generation);
            let accept = self.page == TuiPage::StockDetail
                && self.stock_detail.as_ref().is_some_and(|state| {
                    state.request_generation == generation
                        && &state.security == security
                        && (state.active_connection_generation == 0
                            || connection_generation == 0
                            || state.active_connection_generation == connection_generation)
                });
            if !accept {
                continue;
            }
            if let Some(state) = &mut self.stock_detail {
                match event {
                    StockDetailEvent::Loaded { result, .. } => {
                        if let Some(name) =
                            result.quote.as_ref().and_then(|quote| quote.name.clone())
                        {
                            state.display_name = name;
                        }
                        state.load_state = StockDetailLoadState::Loaded(result);
                    }
                    StockDetailEvent::Failed { error, .. } => {
                        state.load_state =
                            StockDetailLoadState::Error(error.chars().take(160).collect());
                    }
                }
                changed = true;
            }
        }
        changed
    }

    pub fn stock_detail_state(&self) -> Option<&StockDetailPageState> {
        self.stock_detail.as_ref()
    }
}

#[cfg(test)]
pub(super) mod test_support {
    use super::*;

    pub(crate) fn send_failed_event(
        app: &App,
        generation: u64,
        security: Security,
        error: impl Into<String>,
    ) {
        app.stock_detail_tx
            .send(StockDetailEvent::Failed {
                generation,
                security,
                error: error.into(),
            })
            .expect("stock-detail test receiver remains available");
    }

    pub(crate) fn drain_events(app: &mut App) -> bool {
        app.drain_stock_detail_events()
    }
}
