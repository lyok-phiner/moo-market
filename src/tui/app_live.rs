use std::time::Instant;

use crate::{
    tui::{
        ipc::TuiLiveUpdate,
        model::{SelectedSymbolDetail, WatchlistTableRow},
    },
    IpcEvent, Market, Security,
};

use super::{App, ScreenState};
impl App {
    pub fn relative_strength_latest(&self, security: &Security) -> Option<f64> {
        self.relative_strength.engine.latest_value(security)
    }

    pub fn relative_strength_benchmark(&self) -> &Security {
        &self.relative_strength.engine.benchmark
    }

    pub fn relative_strength_strip(
        &self,
        security: &Security,
        visible_count: usize,
    ) -> crate::tui::relative_strength::RelativeStrengthHeatStripView {
        self.relative_strength.strip(security, visible_count)
    }

    pub(super) fn restart_live_updates_for_current_model(&mut self) {
        self.live_updates = None;
        let securities = self
            .current_model()
            .map(|model| securities_from_details(&model.details))
            .unwrap_or_default();
        self.relative_strength.request_universe(securities.clone());
        self.live_updates = Some(self.client.start_live_watchlist_updates(
            securities,
            self.relative_strength.engine.benchmark.clone(),
        ));
    }

    pub(super) fn stop_live_updates(&mut self) {
        self.live_updates = None;
    }

    pub(super) fn drain_live_updates(&mut self) -> bool {
        let mut changed = false;
        let mut updates = Vec::new();
        if let Some(live_updates) = &self.live_updates {
            loop {
                match live_updates.try_recv() {
                    Ok(update) => updates.push(update),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        updates.push(TuiLiveUpdate::Error(
                            "live IPC update stream disconnected".to_string(),
                        ));
                        break;
                    }
                }
            }
        }
        // Check for watchlist mutation results (non-blocking)
        loop {
            match self.wl_rx.try_recv() {
                Ok(outcome) => {
                    changed |= self.apply_watchlist_mutation_outcome(outcome);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // Channel disconnected - clear any pending mutation
                    if self.wl_pending.is_some() {
                        self.set_live_update_error("Watchlist request status unknown".to_string());
                        self.wl_pending = None;
                        changed = true;
                    }
                    break;
                }
            }
        }
        for update in updates {
            changed |= self.apply_live_update(update);
        }
        let now = Instant::now();
        self.live_event_diagnostics.update_stall_state(now);
        self.price_flash.expire_at(now);
        self.maybe_recover_from_stall();
        changed
    }

    /// Attempt automatic recovery from a prolonged stall by restarting the live
    /// IPC session (reconnect + re-subscribe + re-ensure BasicQuote leases)
    /// without Snapshot fallback.
    fn maybe_recover_from_stall(&mut self) {
        let now = Instant::now();
        if !self.live_event_diagnostics.should_attempt_recovery(now) {
            return;
        }
        self.live_event_diagnostics.record_recovery_attempt();
        self.restart_live_updates_for_current_model();
    }

    pub(super) fn apply_live_update(&mut self, update: TuiLiveUpdate) -> bool {
        match update {
            TuiLiveUpdate::Connected => {
                self.live_event_diagnostics.record_connected();
                self.clear_live_update_error()
            }
            TuiLiveUpdate::Reconnecting(message) => {
                self.relative_strength.mark_reconnecting();
                self.live_event_diagnostics.record_reconnecting(&message);
                self.set_live_update_error(message)
            }
            TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(view))
            | TuiLiveUpdate::InitialSymbolView(view) => {
                self.live_event_diagnostics
                    .record_symbol_view(&view, Instant::now());
                self.data_integrity.check(&view, Instant::now());
                self.apply_symbol_view_update(&view)
            }
            TuiLiveUpdate::KlineHistory(results) => self.relative_strength.ingest_results(results),
            TuiLiveUpdate::Event(IpcEvent::KlineUpdated { candle }) => {
                self.relative_strength.ingest_update(&candle)
            }
            TuiLiveUpdate::Event(_) => false,
            TuiLiveUpdate::Error(message) => self.set_live_update_error(message),
        }
    }

    fn apply_watchlist_mutation_outcome(
        &mut self,
        outcome: crate::tui::watchlist_mutation::WatchlistMutationOutcome,
    ) -> bool {
        if self
            .wl_pending
            .as_ref()
            .is_some_and(|p| p.request_id == outcome.request_id())
        {
            self.wl_pending = None;
        }
        use crate::tui::watchlist_mutation::WatchlistMutationOutcome as WO;
        match outcome {
            WO::Success {
                symbol,
                operation,
                group_name,
                ..
            } => {
                let label = crate::api::helpers::format_symbol(&symbol);
                let group = group_name.as_str();
                let msg = match operation {
                    crate::WatchlistModifyOperation::Add => format!("Added {label} to {group}"),
                    _ => format!("Removed {label} from {group}"),
                };
                self.set_live_update_error(msg)
            }
            WO::RemoteError {
                symbol, message, ..
            } => {
                let label = crate::api::helpers::format_symbol(&symbol);
                self.set_live_update_error(format!("Watchlist {label}: {message}"))
            }
            WO::Timeout { symbol, .. } => {
                let label = crate::api::helpers::format_symbol(&symbol);
                self.set_live_update_error(format!(
                    "Watchlist {label}: request timed out; final state is unknown"
                ))
            }
            WO::ConnectionLost { symbol, .. } => {
                let label = crate::api::helpers::format_symbol(&symbol);
                self.set_live_update_error(format!(
                    "Watchlist {label}: request status unknown after connection loss"
                ))
            }
            WO::ProtocolMismatch { .. } => self.set_live_update_error(
                "Watchlist response did not match the pending request".to_string(),
            ),
        }
    }

    pub(super) fn set_live_update_error(&mut self, message: String) -> bool {
        match &mut self.state {
            ScreenState::Loaded { last_error, .. } => {
                if last_error.as_deref() == Some(message.as_str()) {
                    return false;
                }
                *last_error = Some(message);
                true
            }
            ScreenState::Loading | ScreenState::Error { .. } => false,
        }
    }

    fn clear_live_update_error(&mut self) -> bool {
        match &mut self.state {
            ScreenState::Loaded { last_error, .. } if last_error.is_some() => {
                *last_error = None;
                true
            }
            ScreenState::Loaded { .. } | ScreenState::Loading | ScreenState::Error { .. } => false,
        }
    }

    pub(super) fn update_core_quote(&mut self, view: &crate::SymbolView) -> bool {
        if self.core_symbols.is_empty() {
            return false;
        }
        let Some(current) = self.core_quotes.get_mut(&view.symbol) else {
            tracing::debug!(
                symbol = %crate::api::helpers::format_symbol(&view.symbol),
                "TUI core quote did not match configured full Security identity"
            );
            return false;
        };
        let quote = match &view.quote {
            Some(q) => q,
            None => {
                tracing::debug!(
                    symbol = %crate::api::helpers::format_symbol(&view.symbol),
                    "TUI core quote matched but had no quote"
                );
                return false;
            }
        };
        tracing::debug!(
            symbol = %crate::api::helpers::format_symbol(&view.symbol),
            "TUI core quote matched configured full Security identity"
        );
        let new_price = quote.last_price.as_deref().map(format_display_price);
        let new_pct = quote.change_rate.as_deref().map(format_percent);
        let new_live = new_price.is_some();
        let changed = current.last_price != new_price
            || current.change_percent != new_pct
            || current.live != new_live;
        current.last_price = new_price;
        current.change_percent = new_pct;
        current.live = new_live;
        changed
    }

    fn apply_symbol_view_update(&mut self, view: &crate::SymbolView) -> bool {
        let changed = self.update_core_quote(view);
        let ScreenState::Loaded { model, .. } = &mut self.state else {
            return changed;
        };
        let symbol = crate::api::helpers::format_symbol(&view.symbol);
        let Some(index) = model
            .details
            .iter()
            .position(|detail| detail.symbol == symbol)
        else {
            return changed;
        };

        let before_row = model.rows[index].clone();
        let before_detail = model.details[index].clone();
        apply_symbol_view_to_row(&mut model.rows[index], view);
        apply_symbol_view_to_detail(&mut model.details[index], view);
        let row_changed = model.rows[index] != before_row;
        if row_changed {
            self.price_flash.record_change(
                &symbol,
                &before_row.last,
                &model.rows[index].last,
                Instant::now(),
            );
        }
        row_changed || model.details[index] != before_detail
    }
}

fn securities_from_details(details: &[SelectedSymbolDetail]) -> Vec<Security> {
    details
        .iter()
        .filter_map(|detail| security_from_symbol(&detail.symbol))
        .collect()
}

fn security_from_symbol(symbol: &str) -> Option<Security> {
    let (market, code) = symbol.split_once('.')?;
    let market = match market {
        "US" => Market::Us,
        "HK" => Market::Hk,
        "CN" => Market::Cn,
        other => Market::Unknown(other.to_string()),
    };
    Some(Security::new(market, code))
}

fn apply_symbol_view_to_row(row: &mut WatchlistTableRow, view: &crate::SymbolView) {
    if let Some(quote) = &view.quote {
        row.last = quote
            .last_price
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        row.change = quote
            .change
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        row.change_rate = quote
            .change_rate
            .as_deref()
            .map(format_percent)
            .unwrap_or_else(|| "-".to_string());
        row.snapshot_source = "live".to_string();
        row.errors = "-".to_string();
        row.live_state = crate::tui::model::LiveRowState::Live;
    }
}

fn apply_symbol_view_to_detail(detail: &mut SelectedSymbolDetail, view: &crate::SymbolView) {
    if let Some(name) = &view.display.name {
        detail.name = name.clone();
    }
    if let Some(quote) = &view.quote {
        detail.snapshot = "live".to_string();
        detail.snapshot_source = "live".to_string();
        detail.last = quote
            .last_price
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        detail.change = quote
            .change
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        detail.change_rate = quote
            .change_rate
            .as_deref()
            .map(format_percent)
            .unwrap_or_else(|| "-".to_string());
        detail.open = quote
            .open_price
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        detail.high = quote
            .high_price
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        detail.low = quote
            .low_price
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        detail.prev_close = quote
            .prev_close_price
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        detail.volume = quote
            .volume
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_string());
        detail.turnover = quote
            .turnover
            .as_deref()
            .map(format_display_price)
            .unwrap_or_else(|| "-".to_string());
        detail.updated_at = quote.update_time.clone().unwrap_or_else(|| "-".to_string());
        detail
            .errors
            .retain(|line| !line.starts_with("quote_time="));
        if let Some(update_time) = &quote.update_time {
            detail.errors.push(format!("quote_time={update_time}"));
        }
    }
}

fn format_display_price(value: &str) -> String {
    value
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map(|value| format!("{value:.2}"))
        .unwrap_or_else(|| "-".to_string())
}

fn format_percent(value: &str) -> String {
    value
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map(|value| format!("{value:.2}%"))
        .unwrap_or_else(|| "-".to_string())
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub(crate) fn apply_live_update_for_test(app: &mut App, update: TuiLiveUpdate) -> bool {
        app.apply_live_update(update)
    }
}
