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
    pub fn relative_strength_latest(&self, security: &Security) -> Option<f64> {
        self.relative_strength.latest_value(security)
    }

    pub fn relative_strength_benchmark(&self) -> &Security {
        &self.relative_strength.engine.benchmark
    }

    pub fn relative_strength_windows(
        &self,
        security: &Security,
    ) -> crate::tui::relative_strength::RelativeStrengthWindows {
        let windows = self.relative_strength.rolling_windows(security);
        let actual_benchmark = self
            .relative_strength
            .engine_benchmark_for_subject(security)
            .map(crate::api::helpers::format_symbol);
        let feature_state_id = self.relative_strength.feature_state_id();
        let engine_id = self.relative_strength.engine_id_for_subject(security);
        let trace_id = actual_benchmark.as_ref().map(|benchmark| {
            crate::tui::diagnostics::trace_id(
                &crate::api::helpers::format_symbol(security),
                benchmark,
                self.benchmark_assignment_generation,
            )
        });
        crate::tui::diagnostics::emit_rs(
            "app_read",
            trace_id,
            Some(crate::api::helpers::format_symbol(security)),
            actual_benchmark,
            self.benchmark_assignment_generation,
            self.app_id,
            feature_state_id,
            engine_id,
            windows,
            None,
        );
        windows
    }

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
        let mut rs_securities = self
            .membership
            .ready_symbols()
            .unwrap_or_else(|| quote_securities.clone());
        let etf_set = self.etf_market.member_set();
        rs_securities.retain(|s| !etf_set.contains(s));
        self.rebuild_rs_plan();
        let assignments = self.rs_active_plan.as_ref().map_or_else(Vec::new, |plan| {
            plan.subjects
                .values()
                .map(|p| (p.subject.clone(), p.benchmark.clone()))
                .collect()
        });
        self.relative_strength
            .set_assignment_generation(self.benchmark_assignment_generation);
        self.relative_strength
            .request_universe_with_benchmarks(rs_securities.clone(), assignments);
        // Replay valid cached raw benchmark histories into the newly bound
        // subject engines before waiting for network responses.
        let cached_history = self.benchmark_series_cache.ready_history_results();
        if !cached_history.is_empty() {
            self.relative_strength.ingest_results(cached_history);
        }
        self.relative_strength.replay_subject_history();
        let rs_benchmark = self.relative_strength.engine.benchmark.clone();
        let required_benchmarks = self
            .rs_active_plan
            .as_ref()
            .map_or_else(std::collections::BTreeSet::new, |plan| {
                plan.unique_benchmarks.clone()
            });
        let diff = self
            .benchmark_series_cache
            .compute_request_diff(&required_benchmarks);
        for sec in &diff.to_request {
            use crate::tui::benchmark_diagnostics::BenchmarkDiagEvent;
            self.benchmark_diag
                .emit(&BenchmarkDiagEvent::RequestPlanned {
                    security: crate::api::helpers::format_symbol(sec),
                    plan_generation: self.rs_plan_generation,
                });
            self.benchmark_series_cache.mark_loading(sec);
            if *sec == rs_benchmark {
                self.did_emit_request_planned_qqq = true;
            }
        }
        let plan_benchmarks = self
            .rs_active_plan
            .as_ref()
            .map_or_else(std::collections::BTreeSet::new, |p| {
                p.unique_benchmarks.clone()
            });
        // Compute idempotency identity: skip Ensure RS when payload unchanged
        // since last send.
        let payload = crate::tui::ipc_live::build_ipc_payload_securities(
            rs_securities.clone(),
            &plan_benchmarks,
            &self.relative_strength.engine.benchmark,
        );
        let payload_hash = crate::tui::ipc::hash_ensure_rs_payload(&payload);
        let skip_rs_ensure = self.last_ensure_rs_payload_hash == Some(payload_hash);
        if !skip_rs_ensure {
            self.rs_plan_generation = self.rs_plan_generation.wrapping_add(1).max(1);
            self.last_ensure_rs_payload_hash = Some(payload_hash);
        }
        self.live_updates = Some(self.client.start_live_watchlist_updates(
            self.live_session_generation,
            quote_securities,
            self.core_symbols.clone(),
            rs_securities.clone(),
            plan_benchmarks,
            self.relative_strength.engine.benchmark.clone(),
            self.rs_plan_generation,
            skip_rs_ensure,
        ));
        self.last_ipc_plan_generation = self.rs_plan_generation;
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
                self.relative_strength.mark_reconnecting();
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
            TuiLiveUpdate::KlineHistory(results) => {
                let _bench_changed = self.ingest_benchmark_kline(&results);
                self.last_history_ingest_timestamp_ms = Some(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis(),
                );
                self.relative_strength.ingest_results(results)
            }
            TuiLiveUpdate::Event(IpcEvent::KlineUpdated { candle }) => {
                self.last_live_ingest_timestamp_ms = Some(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis(),
                );
                self.relative_strength.ingest_update(&candle)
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

    /// Route kline results for benchmark securities to the series cache.
    fn ingest_benchmark_kline(&mut self, results: &[crate::ipc::KlineHistoryResult]) -> bool {
        use crate::tui::benchmark_diagnostics::BenchmarkDiagEvent;
        use std::hash::{Hash, Hasher};
        let mut changed = false;
        for result in results {
            let Some(entry) = self
                .benchmark_series_cache
                .entries
                .get_mut(&result.security)
            else {
                continue;
            };
            let mut ph = std::collections::hash_map::DefaultHasher::new();
            entry.params.hash(&mut ph);
            let params_hash = ph.finish();
            if !entry.matches_request(&result.security, entry.request_generation, params_hash) {
                continue;
            }
            self.benchmark_diag
                .emit(&BenchmarkDiagEvent::ResponseReceived {
                    security: crate::api::helpers::format_symbol(&result.security),
                    status: format!("{:?}", result.status),
                    bar_count: result.candles.len(),
                });
            match &result.status {
                crate::ipc::KlineHistoryStatus::Ready
                | crate::ipc::KlineHistoryStatus::AlreadyReady => {
                    let bar_count = result.candles.len();
                    let first_ts = result
                        .candles
                        .first()
                        .map(|c| c.time_key.clone())
                        .unwrap_or_default();
                    let last_ts = result
                        .candles
                        .last()
                        .map(|c| c.time_key.clone())
                        .unwrap_or_default();
                    if bar_count == 0 {
                        entry.status = crate::tui::relative_strength::BenchmarkSeriesStatus::Error(
                            crate::tui::relative_strength::BenchmarkSeriesError::NoData,
                        );
                    } else if bar_count < 2 {
                        entry.status = crate::tui::relative_strength::BenchmarkSeriesStatus::Error(
                            crate::tui::relative_strength::BenchmarkSeriesError::InsufficientHistory {
                                actual: bar_count,
                                required: 2,
                            },
                        );
                    } else {
                        entry.status = crate::tui::relative_strength::BenchmarkSeriesStatus::Ready;
                        self.benchmark_diag
                            .emit(&BenchmarkDiagEvent::ResponseAccepted {
                                security: crate::api::helpers::format_symbol(&result.security),
                                generation: entry.request_generation,
                                bar_count,
                            });
                        entry.ready_series =
                            Some(crate::tui::relative_strength::BenchmarkReadySeries {
                                bar_count,
                                first_timestamp: first_ts,
                                last_timestamp: last_ts,
                                received_at: std::time::Instant::now(),
                                candles: result.candles.clone(),
                            });
                        entry.retry.attempt_count = 0;
                    }
                    entry.updated_at = std::time::Instant::now();
                    changed = true;
                }
                _ => {
                    entry.status = crate::tui::relative_strength::BenchmarkSeriesStatus::Error(
                        crate::tui::relative_strength::BenchmarkSeriesError::TemporaryUnavailable,
                    );
                    entry.retry.attempt_count = entry.retry.attempt_count.saturating_add(1);
                    let delay = std::time::Duration::from_secs(
                        2u64.saturating_pow(entry.retry.attempt_count.min(4)),
                    );
                    entry.retry.next_retry_at = std::time::Instant::now() + delay;
                    entry.retry.last_err = result.message.clone();
                    entry.updated_at = std::time::Instant::now();
                    changed = true;
                }
            }
        }
        changed
    }

    fn apply_symbol_view_update(&mut self, view: &crate::SymbolView) -> bool {
        let changed = self.update_core_quote(view);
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
