use std::time::Instant;

use crate::{
    tui::{
        ipc::TuiLiveUpdate,
        model::{SelectedSymbolDetail, WatchlistTableRow},
    },
    IpcEvent, Security,
};

use super::{App, ScreenState, UiMessageSeverity, UiMessageSource};
impl App {
    pub(super) fn restart_live_updates_for_current_model(&mut self) {
        self.live_session_generation = self.live_session_generation.saturating_add(1);
        self.data_integrity
            .begin_session(self.live_session_generation);
        self.live_updates = None;
        let mut quote_securities = self
            .current_model()
            .map(|model| securities_from_details(&model.details))
            .unwrap_or_default();
        // Add ETF members to the subscription so ETF ranking receives quote updates.
        for security in &self.etf_market.members {
            if !quote_securities.contains(security) {
                quote_securities.push(security.clone());
            }
        }
        // Add RS benchmark symbols so the RS pipeline receives benchmark data.
        for security in &self.rs_benchmark_symbols {
            if !quote_securities.contains(security) {
                quote_securities.push(security.clone());
            }
        }
        self.live_updates = Some(self.client.start_live_quote_updates(
            self.live_session_generation,
            quote_securities,
            self.core_symbols.clone(),
        ));
    }

    pub(super) fn stop_live_updates(&mut self) {
        self.live_updates = None;
    }

    pub(super) fn drain_live_updates(&mut self) -> bool {
        let mut changed = false;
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
        changed |= self.drain_membership_refresh();
        changed |= self.drain_reorder_outcomes();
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
                    crate::performance::record(
                        crate::performance::Metric::FirstLiveQuote,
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
                self.apply_symbol_view_update(&view)
            }
            TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(view)) => {
                let now = Instant::now();
                if self
                    .live_event_diagnostics
                    .snapshot_at(now)
                    .total_symbol_updates
                    == 0
                {
                    crate::performance::record(
                        crate::performance::Metric::FirstLiveQuote,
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
                self.apply_symbol_view_update(&view)
            }
            TuiLiveUpdate::Event(IpcEvent::TimelineViewUpdated(tl_view)) => {
                // Feed timeline data into the intraday store
                tracing::info!(
                    symbol = %crate::api::helpers::format_symbol(&tl_view.symbol),
                    stage = "tui_recv",
                    points = tl_view.items.len(),
                    "INTRADAY_TRACE"
                );
                self.apply_timeline_view_update(&tl_view);
                false
            }
            TuiLiveUpdate::Event(_) => false,
            TuiLiveUpdate::Error(message) => self.set_live_update_error(message),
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

    /// Apply a TimelineViewUpdate event to the intraday price series store.
    /// Extracts timestamp and price from each timeline point and feeds it
    /// into the bounded per-symbol intraday store.
    fn apply_timeline_view_update(&mut self, tl_view: &crate::TimelineView) {
        let symbol = crate::api::helpers::format_symbol(&tl_view.symbol);
        let before = self
            .intraday_store
            .get(&symbol)
            .map_or(0, |s| s.points.len());
        let mut accepted = 0usize;
        let mut rejected = 0usize;
        for pt in &tl_view.items {
            // Parse the time string into milliseconds
            // TimelinePointView.time is a String like "2026-07-24 09:30:00"
            let timestamp_ms = parse_timeline_timestamp(&pt.time);
            let Some(ts) = timestamp_ms else {
                rejected += 1;
                continue;
            };
            let Some(price) = pt.price.parse::<f64>().ok() else {
                rejected += 1;
                continue;
            };
            if !price.is_finite() || price <= 0.0 {
                rejected += 1;
                continue;
            }
            accepted += 1;
            let day_ts = (ts / 86_400_000) * 86_400_000;
            let minute_of_day = ts.div_euclid(60_000).rem_euclid(1_440);
            let Some(session_index) = minute_of_day
                .checked_sub(570)
                .filter(|index| *index < 390)
                .map(|index| index as u16)
            else {
                rejected += 1;
                continue;
            };
            let changed =
                crate::tui::watchlist_charts::intraday_contract::feed_intraday_point_at_session(
                    &mut self.intraday_store,
                    &symbol,
                    ts,
                    day_ts,
                    session_index,
                    price,
                );
            tracing::info!(
                symbol = %symbol,
                session_index,
                changed,
                "REFRESH_DIAG stage=store_upsert"
            );
        }
        let after = self
            .intraday_store
            .get(&symbol)
            .map_or(0, |s| s.points.len());
        tracing::info!(
            symbol = %symbol,
            input_count = tl_view.items.len(),
            accepted_count = accepted,
            rejected_count = rejected,
            store_count_before = before,
            store_count_after = after,
            "INTRADAY_DIAG stage=store_updated"
        );
        crate::tui::watchlist_charts::intraday_contract::log_intraday_store_state(
            &self.intraday_store,
            &symbol,
        );
    }

    fn apply_symbol_view_update(&mut self, view: &crate::SymbolView) -> bool {
        let changed = self.update_core_quote(view);
        // Feed quote data through the RS pipeline
        self.feed_rs_pipeline(view);
        // Feed quote data through the intraday price series store
        self.feed_intraday(view);
        if self.etf_market.members.contains(&view.symbol) {
            self.etf_market.quotes.insert(
                view.symbol.clone(),
                crate::tui::etf_market::EtfQuoteView {
                    last_price: view.quote.as_ref().and_then(|q| q.last_price.clone()),
                    change_rate: view.quote.as_ref().and_then(|q| q.change_rate.clone()),
                    change_rate_f64: view.quote.as_ref().and_then(|q| {
                        q.change_rate
                            .as_deref()
                            .and_then(|s| s.trim_end_matches('%').parse::<f64>().ok())
                            .filter(|v| v.is_finite())
                    }),
                    name: view.display.name.clone(),
                },
            );
            self.etf_market.update_rank_movements();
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

/// Parse a timeline timestamp into milliseconds since Unix epoch.
/// Supports "YYYY-MM-DD HH:MM:SS" format and integer epoch milliseconds.
fn parse_timeline_timestamp(timestamp: &str) -> Option<i64> {
    if timestamp.is_empty() {
        return None;
    }
    // Try integer milliseconds first (epoch timestamp)
    if let Ok(ms) = timestamp.parse::<i64>() {
        return Some(ms);
    }
    // Parse "YYYY-MM-DD HH:MM:SS" format
    // Expected length: "2026-07-24 09:30:00" = 19 chars
    if timestamp.len() >= 19
        && timestamp.as_bytes().get(4) == Some(&b'-')
        && timestamp.as_bytes().get(7) == Some(&b'-')
        && timestamp.as_bytes().get(10) == Some(&b' ')
        && timestamp.as_bytes().get(13) == Some(&b':')
        && timestamp.as_bytes().get(16) == Some(&b':')
    {
        let year = timestamp[0..4].parse::<i64>().ok()?;
        let month = timestamp[5..7].parse::<u32>().ok()?;
        let day = timestamp[8..10].parse::<u32>().ok()?;
        let hour = timestamp[11..13].parse::<u32>().ok()?;
        let min = timestamp[14..16].parse::<u32>().ok()?;
        let sec = timestamp[17..19].parse::<u32>().ok()?;
        // Days from Unix epoch (1970-01-01) to given date
        // Using a simplified days-from-epoch calculation
        let days_from_epoch = days_before_year(year) + day_of_year(year, month, day) - 1;
        let unix_secs = days_from_epoch * 86400 + hour as i64 * 3600 + min as i64 * 60 + sec as i64;
        return Some(unix_secs * 1000);
    }
    None
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_before_year(year: i64) -> i64 {
    let y = year - 1;
    y * 365 + y / 4 - y / 100 + y / 400
}

fn day_of_year(year: i64, month: u32, day: u32) -> i64 {
    let days_in_months = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];
    let base = days_in_months[(month - 1) as usize];
    let leap_extra = if month > 2 && is_leap(year) { 1 } else { 0 };
    base as i64 + leap_extra + day as i64
}

fn securities_from_details(details: &[SelectedSymbolDetail]) -> Vec<Security> {
    details
        .iter()
        .map(|detail| detail.security.clone())
        .collect()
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
        .map(crate::tui::formatter::format_decimal_2)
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
