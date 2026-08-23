use std::time::Instant;

use crate::tui::{
    ipc::TuiLiveUpdate,
    model::{SelectedSymbolDetail, WatchlistTableRow},
};
use moo::{IpcEvent, Security};

use super::{App, ScreenState, UiMessageSeverity, UiMessageSource};
use crate::tui::model::format_percent;
fn live_trace_enabled() -> bool {
    std::env::var("MOO_TRACE_LIVE")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

impl App {
    pub(super) fn restart_live_updates_for_current_model(&mut self) {
        self.live_session_generation = self.live_session_generation.saturating_add(1);
        self.data_integrity
            .begin_session(self.live_session_generation);
        self.live_updates = None;
        self.last_synced_timeline_symbol = None;
        self.last_symbol_quotes.clear();
        let mut quote_securities = self
            .current_model()
            .map(|model| securities_from_details(&model.details))
            .unwrap_or_default();
        quote_securities.retain(|security| self.active_custom_group_members.contains(security));
        let timeline_symbols = quote_securities.clone();
        // BUGFIX-B05: the selected row's interest is registered first.
        let priority_symbol = self.current_detail().map(|detail| detail.security.clone());
        // BasicQuote transport may include independent feature symbols. Their
        // events are routed to feature-owned state and cannot create Watchlist rows.
        crate::tui::startup_trace::milestone("LIVE_SESSION_START");
        // Candle K_1M ownership is derived only from the authoritative
        // reconciled membership, never from provisional model rows.
        let candle_symbols = self.candle_universe.symbols.clone();
        if live_trace_enabled() {
            tracing::info!(
                target = "live.runtime",
                stage = "live_session_start",
                generation = self.live_session_generation,
                quote_count = quote_securities.len(),
                candle_count = candle_symbols.len(),
                "live.runtime.session"
            );
        }
        self.live_updates = Some(self.client.start_live_quote_updates(
            self.live_session_generation,
            quote_securities,
            self.core_symbols.clone(),
            Some(timeline_symbols),
            Some(candle_symbols),
            priority_symbol,
        ));
    }

    pub(super) fn stop_live_updates(&mut self) {
        self.live_updates = None;
    }

    pub(super) fn drain_live_updates(&mut self) -> bool {
        let mut changed = false;
        if let Some(symbol) = self.current_detail().map(|detail| detail.security.clone()) {
            // Selection synchronization is edge-triggered. The old code
            // dispatched SelectSymbol on every loop, which did no state work
            // but still emitted a store trace and performed the timeline-key
            // lookup at the live-update cadence.
            if self.last_synced_timeline_symbol.as_ref() != Some(&symbol) {
                crate::tui::startup_trace::emit(
                    "selection_committed",
                    Some(self.live_session_generation),
                    Some(&symbol),
                    None,
                );
                self.data_store
                    .dispatch(crate::tui::data::TuiDataEvent::SelectSymbol(symbol.clone()));
                self.last_synced_timeline_symbol = Some(symbol.clone());
            }
            // Keep Presentation's exact keyed Timeline selection synchronized
            // with the watchlist row selected by the user.
            if self.data_store.activate_timeline_for_symbol(&symbol) {
                changed = true;
            }
        }
        let mut updates = Vec::new();
        if let Some(live_updates) = &self.live_updates {
            if live_updates.generation() != self.live_session_generation {
                tracing::debug!(
                    event_session_generation = live_updates.generation(),
                    live_session_generation = self.live_session_generation,
                    event_disposition = "old_session_dropped",
                    "dropping obsolete live session"
                );
                return changed;
            }
            loop {
                match live_updates.try_recv() {
                    Ok(update) => updates.push(update),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        updates.push(TuiLiveUpdate::Reconnecting(
                            "live IPC update stream disconnected".to_string(),
                        ));
                        break;
                    }
                }
            }
        }
        // Coalesce: when multiple SymbolViewUpdated events for the same
        // symbol arrive in one batch, keep only the latest one.  This
        // avoids redundant row updates, RS pipeline feeds, and ETF quote
        // applications for superseded snapshots.
        if updates.len() > 1 {
            coalesce_symbol_view_updates(&mut updates);
        }
        // Note: drain_membership_refresh() and drain_reorder_outcomes() are
        // called by the outer event loop; they are not duplicated here.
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
                        self.publish_status(
                            UiMessageSeverity::Warning,
                            UiMessageSource::WatchlistMutation,
                            "Watchlist request status unknown".to_string(),
                        );
                        self.wl_pending = None;
                        changed = true;
                    }
                    break;
                }
            }
        }

        changed |= self.drain_stock_detail_events();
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

    pub fn apply_live_update(&mut self, update: TuiLiveUpdate) -> bool {
        match update {
            TuiLiveUpdate::Connected => {
                crate::tui::startup_trace::emit(
                    "ipc_connected",
                    Some(self.live_session_generation),
                    None,
                    None,
                );
                self.data_store
                    .dispatch(crate::tui::data::TuiDataEvent::IpcConnected {
                        client_generation: self.live_session_generation,
                    });
                crate::tui::startup::record_timing(
                    "daemon_live_connected",
                    self.process_started_at,
                    "background_ipc_wait",
                );
                let recovered = self
                    .live_event_diagnostics
                    .snapshot_at(Instant::now())
                    .reconnect_count
                    > 0;
                self.live_event_diagnostics.record_connected();
                let mut changed = self.clear_live_update_error();
                changed |= self.membership_reconnect();

                // Resync request/response state immediately; do not wait for a
                // future push after a stream reconnect.
                self.refresh_core_quotes();
                if recovered {
                    changed |= self.publish_status(
                        UiMessageSeverity::Success,
                        UiMessageSource::LiveIpc,
                        "live IPC update stream recovered".into(),
                    );
                }
                changed
            }
            TuiLiveUpdate::Reconnecting(message) => {
                self.data_store
                    .dispatch(crate::tui::data::TuiDataEvent::IpcDisconnected);
                self.live_event_diagnostics.record_reconnecting(&message);
                self.set_live_update_error(message)
            }
            TuiLiveUpdate::InitialSymbolView(view) => {
                let now = Instant::now();
                if self
                    .live_event_diagnostics
                    .snapshot_at(now)
                    .total_symbol_updates
                    == 0
                {
                    crate::tui::startup_trace::emit(
                        "selected_quote_ready",
                        Some(self.live_session_generation),
                        Some(&view.symbol),
                        None,
                    );
                    moo::performance::record(
                        moo::performance::Metric::FirstLiveQuote,
                        self.process_started_at.elapsed(),
                    );
                    crate::tui::startup::record_timing(
                        "first_live_quote",
                        self.process_started_at,
                        "background_event_wait",
                    );
                }
                self.live_event_diagnostics.record_symbol_view(&view, now);
                if self.membership_view(&view.symbol)
                    == crate::tui::watchlist_membership::MembershipView::Member
                {
                    self.data_integrity.check_initial(&view, now);
                }
                let duplicate = self.remember_quote_and_check_duplicate(&view);
                if duplicate {
                    // Preserve duplicate detection for diagnostics, but do
                    // not re-run RS, ETF ranking, or row/detail formatting or
                    // request a draw for an unchanged snapshot.
                    return false;
                }
                if live_trace_enabled() {
                    tracing::info!(target = "live.runtime", stage = "quote_event", symbol = %moo::api::helpers::format_symbol(&view.symbol), "live.runtime.quote_event");
                }
                self.apply_symbol_view_update(&view)
            }
            TuiLiveUpdate::Event(
                event @ (IpcEvent::CanonicalCandleSnapshot(_) | IpcEvent::CanonicalCandleUpdate(_)),
            ) => {
                let accepted = crate::tui::ipc_adapter::timeline::event_to_data_event(&event)
                    .is_some_and(|data_event| self.data_store.dispatch(data_event));
                if live_trace_enabled() {
                    tracing::info!(
                        target = "live.runtime",
                        stage = "candle_event",
                        accepted,
                        "live.runtime.candle_update"
                    );
                }
                accepted
            }
            update @ TuiLiveUpdate::Event(IpcEvent::TimelineSnapshotUpdated(_))
            | update @ TuiLiveUpdate::Event(IpcEvent::TimelineReplacement(_))
            | update @ TuiLiveUpdate::Event(IpcEvent::TimelineStatus(_))
            | update @ TuiLiveUpdate::Event(IpcEvent::TimelineResetRequired(_))
            | update @ TuiLiveUpdate::Event(IpcEvent::TimelineSnapshotUpdatedByKey(_))
            | update @ TuiLiveUpdate::Event(IpcEvent::TimelineReplacementByKey(_))
            | update @ TuiLiveUpdate::Event(IpcEvent::TimelineStatusByKey(_))
            | update @ TuiLiveUpdate::Event(IpcEvent::TimelineResetRequiredByKey(_)) => {
                if let TuiLiveUpdate::Event(event) = update {
                    let symbol = timeline_event_symbol(&event);
                    crate::tui::startup_trace::emit(
                        "timeline_event_received",
                        Some(self.live_session_generation),
                        symbol.as_ref(),
                        None,
                    );
                    moo::timeline_handoff_trace::event(&event, "event_dequeue");
                    if let Some(data_event) =
                        crate::tui::ipc_adapter::timeline::event_to_data_event(&event)
                    {
                        let accepted = match data_event {
                            crate::tui::data::TuiDataEvent::TimelineKeyStatus {
                                key,
                                status,
                                generation,
                                revision,
                            } => self.apply_timeline_lifecycle_transition(
                                &key, status, generation, revision,
                            ),
                            other => {
                                let accepted = self.data_store.dispatch(other);
                                if accepted {
                                    if live_trace_enabled() {
                                        tracing::info!(target = "live.runtime", stage = "rs_input_accepted", symbol = ?timeline_event_symbol(&event), "live.runtime.rs_update");
                                    }
                                    if let Some(event_symbol) = timeline_event_symbol(&event) {
                                        let _ = self.recompute_live_rs_for_event(event_symbol);
                                    }
                                }
                                accepted
                            }
                        };
                        crate::tui::startup_trace::emit(
                            if accepted {
                                "timeline_event_applied"
                            } else {
                                "timeline_event_rejected"
                            },
                            Some(self.live_session_generation),
                            symbol.as_ref(),
                            if accepted {
                                None
                            } else {
                                Some("stale_or_duplicate")
                            },
                        );
                        tracing::info!(target: "timeline_handoff", accepted, "TIMELINE_HANDOFF_DISPATCH");
                        if moo::timeline_handoff_trace::refresh_enabled() {
                            tracing::info!(target: "timeline_refresh", stage = "APP_RENDER_SCHEDULE", accepted, render_will_run = true, "TIMELINE_REFRESH_TRACE");
                        }
                        if accepted && self.data_store.active_timeline_key().is_some() {
                            // The chart state became ready/renderable.
                            if let Some(snapshot) = symbol.as_ref().and_then(|s| {
                                self.data_store
                                    .timeline_key_for_symbol(s)
                                    .and_then(|key| self.data_store.timeline_snapshot_by_key(&key))
                            }) {
                                if !snapshot.points.is_empty()
                                    && matches!(
                                        snapshot.status,
                                        crate::tui::data::TimelineClientStatus::Ready
                                    )
                                {
                                    tracing::info!(target: "tui_attach_trace", symbol = %moo::api::helpers::format_symbol(symbol.as_ref().unwrap()), generation = snapshot.generation, revision = snapshot.revision, points = snapshot.points.len(), "TUI_TIMELINE_STORE_INSTALLED");
                                    if crate::tui::startup::p072_acceptance_trace_enabled() {
                                        if let Some(canonical) = snapshot.canonical.as_ref() {
                                            tracing::info!(target: "p072_acceptance", "P072_INTRADAY_CANONICAL symbol={} canonical_key={:?} completed_revision={} market_session={} point_count={}", moo::api::helpers::format_symbol(symbol.as_ref().unwrap()), canonical.key, canonical.revision.completed_revision, canonical.key.market_session, snapshot.points.len());
                                        }
                                    }
                                    tracing::info!(target: "tui_attach_trace", symbol = %moo::api::helpers::format_symbol(symbol.as_ref().unwrap()), "TUI_INTRADAY_MODEL_READY");
                                    crate::tui::startup_trace::emit(
                                        "chart_state_ready",
                                        Some(self.live_session_generation),
                                        symbol.as_ref(),
                                        None,
                                    );
                                }
                            }
                        }
                        // BUGFIX-B06: request a draw only when the event was
                        // accepted.  Rejected (stale/duplicate) timeline events
                        // change no state and must not force a full render
                        // during bulk hydration.
                        return accepted;
                    }
                    tracing::info!(target: "timeline_handoff", conversion = false, "TIMELINE_HANDOFF_ADAPTER");
                }
                false
            }
            TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(view)) => {
                let now = Instant::now();
                if self
                    .live_event_diagnostics
                    .snapshot_at(now)
                    .total_symbol_updates
                    == 0
                {
                    moo::performance::record(
                        moo::performance::Metric::FirstLiveQuote,
                        self.process_started_at.elapsed(),
                    );
                    crate::tui::startup::record_timing(
                        "first_live_quote",
                        self.process_started_at,
                        "background_event_wait",
                    );
                }
                self.live_event_diagnostics.record_symbol_view(&view, now);
                if self.membership_view(&view.symbol)
                    == crate::tui::watchlist_membership::MembershipView::Member
                {
                    self.data_integrity.check(&view, now);
                }
                let duplicate = self.remember_quote_and_check_duplicate(&view);
                if duplicate {
                    return false;
                }
                self.apply_symbol_view_update(&view)
            }
            TuiLiveUpdate::Event(IpcEvent::StatusChanged(status)) => {
                // P194: propagate daemon `ReadyButRefreshRequired` / Ready
                // transitions live so the persistent stale indicator appears
                // and clears without re-session load or OpenD access.
                let changed = self.daemon_status.as_ref() != Some(&status);
                self.daemon_status = Some(status);
                changed
            }
            TuiLiveUpdate::Event(_) => false,
            TuiLiveUpdate::Error(message) => self.set_live_update_error(message),
        }
    }

    /// Remember a quote payload and report whether this IPC snapshot repeats
    /// the last payload for the symbol. The cache is bounded by the active
    /// live session and is cleared when that session is replaced.
    fn remember_quote_and_check_duplicate(&mut self, view: &moo::SymbolView) -> bool {
        let Some(quote) = view.quote.as_ref() else {
            return false;
        };
        let duplicate = self
            .last_symbol_quotes
            .get(&view.symbol)
            .is_some_and(|previous| previous.as_ref() == Some(quote));
        self.last_symbol_quotes
            .insert(view.symbol.clone(), Some(quote.clone()));
        duplicate
    }

    pub(super) fn update_core_quote(&mut self, view: &moo::SymbolView) -> bool {
        if self.core_symbols.is_empty() {
            return false;
        }
        let Some(current) = self.core_quotes.get_mut(&view.symbol) else {
            tracing::debug!(
                symbol = %moo::api::helpers::format_symbol(&view.symbol),
                "TUI core quote did not match configured full Security identity"
            );
            return false;
        };
        let quote = match &view.quote {
            Some(q) => q,
            None => {
                tracing::debug!(
                    symbol = %moo::api::helpers::format_symbol(&view.symbol),
                    "TUI core quote matched but had no quote"
                );
                return false;
            }
        };
        tracing::debug!(
            symbol = %moo::api::helpers::format_symbol(&view.symbol),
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

    fn apply_symbol_view_update(&mut self, view: &moo::SymbolView) -> bool {
        let changed = self.update_core_quote(view);
        // Independent benchmark owners receive updates regardless of Watchlist membership.
        self.feed_rs_pipeline(view);
        self.etf_market.apply_cached_quote(view);
        if !self.active_custom_group_members.contains(&view.symbol) {
            tracing::debug!(
                symbol = %moo::api::helpers::format_symbol(&view.symbol),
                "routed outside-group live symbol to independent feature state"
            );
            return changed;
        }
        let ScreenState::Loaded { model, .. } = &mut self.state else {
            return changed;
        };
        let symbol = crate::tui::display_code::display_security(&view.symbol);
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
            // GOV-013: flash identity is the canonical `Security` — display
            // strings are presentation only.
            self.price_flash.record_change(
                &view.symbol,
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
        .map(|detail| detail.security.clone())
        .collect()
}

/// Extract the symbol from a timeline IPC event for correlation tracing.
fn timeline_event_symbol(event: &IpcEvent) -> Option<Security> {
    match event {
        IpcEvent::TimelineSnapshotUpdated(snapshot) | IpcEvent::TimelineReplacement(snapshot) => {
            Some(snapshot.symbol.clone())
        }
        IpcEvent::TimelineStatus(status) => Some(status.symbol.clone()),
        IpcEvent::TimelineResetRequired(reset) => Some(reset.symbol.clone()),
        IpcEvent::TimelineSnapshotUpdatedByKey(envelope)
        | IpcEvent::TimelineReplacementByKey(envelope) => Some(envelope.snapshot.symbol.clone()),
        IpcEvent::TimelineStatusByKey(status) => Some(status.key.symbol.clone()),
        IpcEvent::TimelineResetRequiredByKey(reset) => Some(reset.key.symbol.clone()),
        _ => None,
    }
}

fn apply_symbol_view_to_row(row: &mut WatchlistTableRow, view: &moo::SymbolView) {
    // R3M-004 — direct propagation; independent of quote presence so a valid
    // rolling value is never lost to a quote-less view. Never synthesized.
    row.rolling_3m_pct = view.rolling_3m_pct;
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

fn apply_symbol_view_to_detail(detail: &mut SelectedSymbolDetail, view: &moo::SymbolView) {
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
        .map(crate::tui::formatter::format_decimal_2)
        .unwrap_or_else(|| "-".to_string())
}

/// Coalesce SymbolViewUpdated events within a drained batch: when multiple
/// updates for the same symbol are present, earlier ones are replaced by a
/// no-op placeholder so only the latest update is applied.  All non-
/// SymbolViewUpdated events are left in their original positions to preserve
/// ordering semantics.
fn coalesce_symbol_view_updates(updates: &mut Vec<TuiLiveUpdate>) {
    // Keep the last snapshot per symbol in one linear pass. Repeated Vec::remove
    // plus index repair made a large quote burst quadratic before it reached
    // the already-coalesced application path.
    let mut seen = std::collections::HashSet::new();
    let mut coalesced = Vec::with_capacity(updates.len());
    for update in updates.drain(..).rev() {
        let keep = match &update {
            TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(view)) => {
                seen.insert(view.symbol.clone())
            }
            _ => true,
        };
        if keep {
            coalesced.push(update);
        }
    }
    coalesced.reverse();
    *updates = coalesced;
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    pub(crate) fn apply_live_update_for_test(app: &mut App, update: TuiLiveUpdate) -> bool {
        app.apply_live_update(update)
    }
    /// R3M-003 — test access to the coalescing pass.
    pub(crate) fn coalesce_symbol_view_updates_for_test(updates: &mut Vec<TuiLiveUpdate>) {
        coalesce_symbol_view_updates(updates)
    }
}
