//! TUI single-writer event loop (GOV-007 extraction from app.rs).
//!
//! Owns the *coordination* of the loop only: event-source draining order,
//! input dispatch timing, draw-scheduler request/take order, render call
//! position, poll cadence, and shutdown behavior. All state mutations are
//! performed through existing `App` methods; canonical state remains on `App`.
//! startup.rs retains startup business logic; this module only decides
//! when/how the loop drains startup events.

use crossterm::event::{self, Event};
use ratatui::Terminal;
use std::time::{Duration, Instant};

use super::app_draw_scheduler::{request_draw, DrawReasons, DrawSchedulerState};
use super::App;
use crate::tui::render;
use crate::tui::startup::StartupEvent;

pub(super) const LIVE_UPDATE_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// makes `event::poll` return immediately every iteration, so the loop spins
/// at 100%+ CPU (measured 142-198% on a canonical host). The floor bounds the
/// wakeup rate to ~200Hz regardless of the event source; idle iterations still
/// block in `event::poll(LIVE_UPDATE_POLL_INTERVAL)`.
pub(super) const MAIN_LOOP_MIN_PERIOD: Duration = Duration::from_millis(5);

/// Bounded-wakeup floor (BUGFIX-B01): returns the amount to sleep so a loop
/// iteration never completes faster than `min_period`, regardless of how
/// often the event source reports ready. Pure function for deterministic
/// tests.
pub(crate) fn main_loop_remaining_sleep(elapsed: Duration, min_period: Duration) -> Duration {
    if elapsed < min_period {
        min_period - elapsed
    } else {
        Duration::ZERO
    }
}

/// Startup retry decision (BUGFIX-B01): a retry is due only when no startup
/// worker is active AND the backoff deadline has passed. Pure function for
/// deterministic tests.
pub(crate) fn startup_retry_due(
    worker_active: bool,
    retry_at: Option<Instant>,
    now: Instant,
) -> bool {
    !worker_active && retry_at.is_some_and(|deadline| now >= deadline)
}

impl App {
    pub(super) fn main_poll_timeout_at(&self, _now: Instant) -> Duration {
        LIVE_UPDATE_POLL_INTERVAL
    }

    pub(super) fn drain_startup_events(&mut self) -> bool {
        let mut changed = false;
        let mut events = Vec::new();
        if let Some(worker) = &self.startup_worker {
            let expected_generation = if self.startup_worker_is_rs_only {
                self.rs_hydration_generation
            } else {
                self.startup_generation
            };
            if worker.generation() != expected_generation {
                return false;
            }
            loop {
                match worker.try_recv() {
                    Ok(event) => {
                        if let StartupEvent::RsBatch(Ok(batch)) = &event {
                            tracing::info!(target: "rs_switch_trace", stage = "RS_BATCH_CHANNEL_RECV", benchmark = %batch.benchmark, rs_hydration_generation = batch.startup_generation, policy_generation = batch.benchmark_policy_generation, symbol_count = batch.results.len(), sample_count = batch.results.iter().map(|r| r.samples.len()).sum::<usize>(), "RS batch received by TUI");
                        }
                        events.push(event)
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        events.push(StartupEvent::Complete);
                        break;
                    }
                }
            }
        }
        for event in events {
            changed = true;
            match event {
                StartupEvent::Membership(result) => {
                    let result = *result;
                    let failed = result.is_err();
                    self.apply_membership_result(result, self.current_group.clone());
                    if failed {
                        self.startup_retry_attempt = self.startup_retry_attempt.saturating_add(1);
                        let delay = crate::tui::startup::retry_delay(self.startup_retry_attempt);
                        self.startup_retry_at = Some(Instant::now() + delay);
                        tracing::warn!(
                            attempt = self.startup_retry_attempt,
                            delay_ms = delay.as_millis(),
                            failure_category = "transient_daemon_ipc",
                            "TUI startup retry scheduled"
                        );
                    } else {
                        self.startup_retry_attempt = 0;
                        self.startup_retry_at = None;
                        // BUGFIX-B05 clean break: the StartupWorker's
                        // membership result is authoritative and fresh; the
                        // duplicate refresh_membership(Startup) IPC round trip
                        // is deleted (it competed with the live session for
                        // daemon/OpenD and delayed the first quote/chart).
                    }
                }
                StartupEvent::Breadth(result) => {
                    self.market_breadth
                        .apply_refresh_result(result, Instant::now());
                }
                StartupEvent::EtfMembership(result) => {
                    match result {
                        Ok(members) => {
                            self.etf_market.members = members;
                            self.etf_market.update_rank_movements();
                            self.etf_market.error = None;
                            // BUGFIX-B05: cached quote hydration for ETF
                            // members moved to the background worker
                            // (EtfCachedQuotes); must not block the first
                            // chart with synchronous IPC.
                        }
                        Err(error) => self.etf_market.error = Some(error),
                    }
                    self.etf_market.loading = false;
                    self.etf_market.update_rank_movements();
                }
                StartupEvent::EtfCachedQuotes(result) => {
                    // Background hydration (BUGFIX-B05): apply ETF member
                    // cached quotes without synchronous IPC on the main thread.
                    match result {
                        Ok(views) => {
                            for (_, view) in views {
                                self.etf_market.apply_cached_quote(&view);
                            }
                            changed = true;
                        }
                        Err(err) => {
                            tracing::warn!(?err, "background ETF quote hydration failed");
                        }
                    }
                }
                StartupEvent::CoreQuotes(result) => {
                    // Background hydration (BUGFIX-B05): apply cached core
                    // symbol quotes when the worker fetch completes.
                    match result {
                        Ok(views) => {
                            for (security, view) in views {
                                tracing::info!(
                                    target: "watchlist_source_trace",
                                    stage = "background_core_quote",
                                    symbol = %moo::api::helpers::format_symbol(&security),
                                    "WATCHLIST_SOURCE_STAGE"
                                );
                                self.update_core_quote(&view);
                            }
                            changed = true;
                        }
                        Err(err) => {
                            tracing::warn!(?err, "background core quote hydration failed");
                        }
                    }
                }
                StartupEvent::RsRebind(result) => {
                    changed |= self.apply_rs_rebind_result(*result);
                }
                StartupEvent::RsBatch(result) => {
                    // Background hydration (BUGFIX-B05/B08): the full RS
                    // series was computed on the worker; the main thread only
                    // validates the generation and atomically installs the
                    // batch (one transaction, one revision, one draw).
                    match result {
                        Ok(batch) => {
                            if self.apply_rs_batch(batch) {
                                changed = true;
                            }
                        }
                        Err(err) => {
                            tracing::warn!(?err, "background RS hydration failed");
                        }
                    }
                }
                StartupEvent::Complete => {
                    self.startup_worker = None;
                    self.startup_worker_is_rs_only = false;
                    // BUGFIX-B05: the background startup worker finishing is
                    // the authoritative background-hydration-complete signal
                    // (core quotes, ETF quotes, RS candles all fetched).
                    crate::tui::startup_trace::emit(
                        "background_hydration_complete",
                        Some(self.live_session_generation),
                        None,
                        None,
                    );
                }
            }
        }
        if startup_retry_due(
            self.startup_worker.is_none(),
            self.startup_retry_at,
            Instant::now(),
        ) {
            self.load_initial();
            changed = true;
        }
        changed
    }

    pub fn run<W: std::io::Write>(
        &mut self,
        terminal: &mut Terminal<ratatui::backend::CrosstermBackend<W>>,
    ) -> ::std::io::Result<()> {
        let first_frame_started = Instant::now();
        tracing::info!(
            target = "lifecycle",
            stage = "EVENT_LOOP_START",
            "EVENT_LOOP_START"
        );
        let mut draw_scheduler = DrawSchedulerState::new();
        let mut loop_iterations = 0u64;
        let mut frames_drawn = 0u64;
        let mut draws_skipped = 0u64;
        let mut render_requests = 1u64;
        let mut dirty_state_transitions = 1u64;
        let mut input_events = 0u64;
        let mut live_events_drained = 0u64;
        let mut last_perf_summary = Instant::now();
        let shell_draw = crate::tui::startup_trace::milestone_begin("FIRST_SHELL_DRAW_BEGIN");
        let terminal_draw = crate::tui::startup_trace::milestone_begin("TERMINAL_DRAW_BEGIN");
        terminal.draw(|frame| render::draw(frame, self))?;
        tracing::info!(target = "lifecycle", stage = "FIRST_DRAW", "FIRST_DRAW");
        terminal_draw.end();
        crate::tui::startup_trace::milestone("TERMINAL_DRAW_END");
        shell_draw.end();
        crate::tui::startup_trace::milestone("FIRST_SHELL_DRAW_END");
        let _ = draw_scheduler.take();
        frames_drawn += 1;
        if self.prepare_pending_chart_artifacts() {
            request_draw(
                &mut draw_scheduler,
                DrawReasons::startup(),
                &mut render_requests,
                &mut dirty_state_transitions,
            );
        }
        self.emit_chart_first_render_if_ready();
        moo::performance::record(
            moo::performance::Metric::StartupFirstFrame,
            first_frame_started.elapsed(),
        );
        self.first_frame_recorded = true;
        crate::tui::startup::record_timing(
            "first_frame_ready",
            self.process_started_at,
            "synchronous_terminal_setup",
        );
        tracing::info!(
            elapsed_ms = self.process_started_at.elapsed().as_millis(),
            wait_kind = "synchronous_terminal_setup",
            "TUI first frame ready"
        );
        // BUGFIX-B05: the membership worker is started before the health gate
        // (main) so the daemon round trip overlaps terminal setup; only start
        // it here when main did not already.
        if !self.initial_load_started {
            self.load_initial();
        }
        let mut next_health_at: Option<Instant> = None;
        loop {
            loop_iterations += 1;
            let iteration_started_at = Instant::now();
            let now = iteration_started_at;
            self.maybe_emit_rs_health(now, &mut next_health_at);
            if self.sync_status_to_last_error(now) {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::periodic(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
            }
            if self.clear_expired_status(Instant::now()) {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::periodic(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
            }
            if self.drain_startup_events() {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::startup(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
            }
            if self.drain_membership_refresh() {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::membership(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
            }
            if self.drain_group_activation() {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::group(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
            }
            if self.drain_reorder_outcomes() {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::live_data(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
            }
            if self.drain_live_updates() {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::live_data(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
                live_events_drained += 1;
            }
            self.refresh_groups_if_empty();
            // P238: visible state mutation implies a redraw request. Market
            // breadth updates arrive outside the drained-event sources and
            // previously mutated the model without scheduling a frame.
            if self.refresh_market_breadth_if_due() {
                request_draw(
                    &mut draw_scheduler,
                    DrawReasons::live_data(),
                    &mut render_requests,
                    &mut dirty_state_transitions,
                );
            }
            if let Some(reasons) = draw_scheduler.take() {
                let frame_timer =
                    moo::performance::Timer::start(moo::performance::Metric::FrameRender);
                // P238: every presented frame is a complete frame produced by
                // render::draw. Popup cleanup relies on the buffer diff of the
                // next full frame; no popup-specific terminal erase exists.
                let terminal_draw =
                    crate::tui::startup_trace::milestone_begin("TERMINAL_DRAW_BEGIN");
                terminal.draw(|frame| render::draw(frame, self))?;
                terminal_draw.end();
                crate::tui::startup_trace::milestone("TERMINAL_DRAW_END");
                self.emit_chart_first_render_if_ready();
                frame_timer.finish();
                frames_drawn += 1;
                if self.prepare_pending_chart_artifacts() {
                    request_draw(
                        &mut draw_scheduler,
                        DrawReasons::startup(),
                        &mut render_requests,
                        &mut dirty_state_transitions,
                    );
                }
                if moo::timeline_handoff_trace::refresh_enabled()
                    && last_perf_summary.elapsed() >= Duration::from_secs(1)
                {
                    tracing::info!(target: "timeline_refresh", stage = "EVENT_LOOP_PERF_SUMMARY", interval_ms = last_perf_summary.elapsed().as_millis(), loop_iterations, draw_requests = render_requests, frames_drawn, draws_skipped, draws_coalesced = render_requests.saturating_sub(frames_drawn), dirty_state_transitions, input_events, live_events_drained, startup_events_drained = 0u64, membership_events_drained = 0u64, group_events_drained = 0u64, periodic_refresh_requests = reasons.contains(DrawReasons::periodic()) as u64, idle_iterations = draws_skipped, max_draw_duration_us = 0u64, total_draw_duration_us = 0u64, max_input_wait_us = 0u64, max_live_batch_size = live_events_drained, rs_batch_points_computed = self.rs_runtime.health.rs_batch_points_computed, rs_batch_commits = self.rs_runtime.health.rs_batch_commits, rs_batch_revision_bumps = self.rs_runtime.health.rs_batch_revision_bumps, "TIMELINE_REFRESH_TRACE");
                    last_perf_summary = Instant::now();
                    loop_iterations = 0;
                    frames_drawn = 0;
                    draws_skipped = 0;
                    render_requests = 0;
                    dirty_state_transitions = 0;
                    input_events = 0;
                    live_events_drained = 0;
                }
            } else {
                draws_skipped += 1;
            }
            let poll_timeout = self.main_poll_timeout_at(Instant::now());
            if event::poll(poll_timeout)? {
                match event::read()? {
                    Event::Key(key) => {
                        input_events += 1;
                        let picker_open = self.picker_open();
                        let benchmark_picker_open = self.benchmark_picker_open();
                        let chart_symbol_picker_open = self.chart_symbol_picker_open();
                        let help_open = self.show_help;
                        let manual_add_open = self.manual_add_open();
                        if self.input_trace_enabled() {
                            tracing::info!(
                                target: "tui_input_trace",
                                event = "RAW_KEY_EVENT",
                                key_code = ?key.code,
                                character = match key.code { crossterm::event::KeyCode::Char(ch) => Some(ch.to_string()), _ => None },
                                modifiers = ?key.modifiers,
                                key_kind = ?key.kind,
                                terminal_event_type = "Key",
                                modal_state = self.input_trace_modal_state(),
                                focused_panel = ?self.main_panel_focus,
                                selected_symbol = %self.input_trace_selected_symbol(),
                                benchmark_picker_open,
                                "production raw key event"
                            );
                        }
                        let action = crate::tui::input::map_key_event_with_benchmark_picker(
                            key,
                            picker_open,
                            benchmark_picker_open,
                            chart_symbol_picker_open,
                            help_open,
                            manual_add_open,
                        );
                        if self.input_trace_enabled() {
                            tracing::info!(
                                target: "tui_input_trace",
                                event = "KEY_ACTION_MAPPING",
                                key_code = ?key.code,
                                modifiers = ?key.modifiers,
                                key_kind = ?key.kind,
                                mapped_action = ?action,
                                modal_state = self.input_trace_modal_state(),
                                focused_panel = ?self.main_panel_focus,
                                selected_symbol = %self.input_trace_selected_symbol(),
                                "production key mapping result"
                            );
                        }

                        if let Some(action) = action {
                            if self.apply(action) {
                                return Ok(());
                            }
                            request_draw(
                                &mut draw_scheduler,
                                DrawReasons::input(),
                                &mut render_requests,
                                &mut dirty_state_transitions,
                            );
                        }
                    }
                    Event::Resize(_, _) => {
                        // P238: non-key terminal events must not be silently
                        // dropped. A resize changes the visible frame; request
                        // one complete redraw. Ratatui's autoresize resets its
                        // buffers on the next draw, so stale cells from any
                        // size — including popup residue — cannot survive.
                        request_draw(
                            &mut draw_scheduler,
                            DrawReasons::periodic(),
                            &mut render_requests,
                            &mut dirty_state_transitions,
                        );
                    }
                    _ => {}
                }
            }
            // Bounded wakeup rate: under an event flood (poll returning
            // immediately every iteration) this floor keeps the loop at most
            // ~1/MAIN_LOOP_MIN_PERIOD iterations/s, so CPU stays bounded.
            let iteration_elapsed = iteration_started_at.elapsed();
            let remaining = main_loop_remaining_sleep(iteration_elapsed, MAIN_LOOP_MIN_PERIOD);
            if !remaining.is_zero() {
                std::thread::sleep(remaining);
            }
        }
    }
}
