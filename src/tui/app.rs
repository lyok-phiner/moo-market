use super::{
    data_integrity::DataIntegrity,
    etf_market::EtfMarketState,
    ipc::{TuiIpcClient, TuiLiveUpdates},
    live_diagnostics::{LiveEventDiagnostics, LiveEventDiagnosticsSnapshot},
    market_breadth::{MarketBreadthState, MarketBreadthWorkflow},
    membership_refresh::MembershipRefreshWorker,
    model::{DetailScroll, GroupPickerState, LoadedViewModel, MainPanelFocus, WatchlistContext},
    model::{StockDetailPageState, TuiPage},
    preferences::{TuiUiPreferences, CURRENT_TUI_PREFS_VERSION},
    price_flash::PriceFlashState,
    render,
    reorder_worker::{PendingReorder, ReorderCommand, ReorderOutcome},
    startup::{StartupEvent, StartupWorker},
    status_arbitration::{StatusArbitrator, UiMessageSeverity, UiMessageSource},
    us_industry_monitor::{IndustryMonitorState, IndustryMonitorWorkflow},
    watchlist_membership::{
        MembershipView, PendingWatchlistMembershipRequest, WatchlistMembershipState,
    },
    watchlist_mutation::{
        PendingWatchlistMutation, RequestIdAllocator, WatchlistMutationCommand,
        WatchlistMutationOutcome,
    },
};
use crate::app::opend_lifecycle::OpenDLifecycle;
use crate::app::runtime::RSPipelineRuntime;
use crossterm::event::{self, Event};
use ratatui::{backend::Backend, Terminal};
use std::time::{Duration, Instant};
const LIVE_UPDATE_POLL_INTERVAL: Duration = Duration::from_millis(100);
#[path = "app_accessors.rs"]
mod app_accessors;
#[path = "app_actions.rs"]
mod app_actions;
#[path = "app_detail_scroll.rs"]
mod app_detail_scroll;
#[path = "app_group_picker.rs"]
mod app_group_picker;
#[path = "app_init.rs"]
mod app_init;
#[path = "app_live.rs"]
mod app_live;
#[path = "app_manual_add.rs"]
mod app_manual_add;
#[path = "app_market_breadth.rs"]
mod app_market_breadth;
#[path = "app_membership.rs"]
mod app_membership;
#[path = "app_membership_rows.rs"]
mod app_membership_rows;
#[path = "app_modal_routing.rs"]
mod app_modal_routing;
#[path = "app_reload.rs"]
mod app_reload;
#[path = "app_reorder.rs"]
mod app_reorder;
#[path = "app_rows.rs"]
mod app_rows;
#[path = "app_status.rs"]
mod app_status;
#[path = "app_stock_detail.rs"]
mod app_stock_detail;
#[path = "app_us_industry.rs"]
mod app_us_industry;
#[path = "app_visible_groups.rs"]
mod app_visible_groups;
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum ScreenState {
    Loading,
    Loaded {
        model: LoadedViewModel,
        last_error: Option<String>,
    },
    Error {
        message: String,
    },
}
pub struct App {
    client: TuiIpcClient,
    show_status: bool,
    show_detail: bool,
    show_help: bool,
    app_id: u64,
    detail_scroll: DetailScroll,
    detail_visible_body_rows: std::cell::Cell<usize>,
    industry_constituent_visible_rows: std::cell::Cell<usize>,
    watchlist_context: WatchlistContext,
    visible_watchlist_focus: crate::tui::model::VisibleWatchlistFocus,
    visible_group_index: usize,
    visible_group_scroll_offset: usize,
    visible_group_viewport_width: std::cell::Cell<usize>,
    current_group: Option<String>,
    group_picker: Option<GroupPickerState>,
    state: ScreenState,
    process_started_at: Instant,
    first_frame_recorded: bool,
    startup_generation: u64,
    startup_worker: Option<StartupWorker>,
    startup_retry_attempt: u32,
    startup_retry_at: Option<Instant>,
    manual_add_input: Option<String>,
    manual_add_restore_focus: Option<MainPanelFocus>,
    live_updates: Option<TuiLiveUpdates>,
    live_event_diagnostics: LiveEventDiagnostics,
    data_integrity: DataIntegrity,
    price_flash: PriceFlashState,
    main_panel_focus: MainPanelFocus,
    core_symbols: Vec<crate::Security>,
    core_quotes:
        std::collections::HashMap<crate::Security, crate::tui::core_symbols::CoreSymbolQuoteView>,

    wl_pending: Option<PendingWatchlistMutation>,
    wl_rx: ::std::sync::mpsc::Receiver<WatchlistMutationOutcome>,
    wl_cmd_tx: ::std::sync::mpsc::Sender<WatchlistMutationCommand>,
    wl_allocator: RequestIdAllocator,
    reorder_pending: Option<PendingReorder>,
    reorder_cmd_tx: ::std::sync::mpsc::Sender<ReorderCommand>,
    reorder_rx: ::std::sync::mpsc::Receiver<ReorderOutcome>,
    status_arb: StatusArbitrator,
    membership: WatchlistMembershipState,
    membership_pending: Option<PendingWatchlistMembershipRequest>,
    membership_refresh_queued: bool,
    membership_worker: MembershipRefreshWorker,
    group_activation_generation: u64,
    group_activation_pending: Option<crate::tui::group_activation::PendingGroupActivation>,
    group_activation_error: Option<String>,
    group_activation_inflight: std::collections::HashMap<Option<String>, u64>,
    group_activation_worker: crate::tui::group_activation::GroupActivationWorker,
    membership_generation: u64,
    membership_ttl: Duration,
    group_refresh_generation: u64,
    group_refresh_in_flight: bool,
    group_refresh_last_attempt: Option<Instant>,
    daemon_status: Option<crate::daemon::DaemonStatus>,
    live_session_generation: u64,
    #[allow(dead_code)]
    pub(crate) last_live_ingest_timestamp_ms: Option<u128>,
    #[allow(dead_code)]
    pub(crate) last_history_ingest_timestamp_ms: Option<u128>,
    market_breadth: MarketBreadthWorkflow,
    us_industry_monitor: IndustryMonitorWorkflow,
    pub etf_market: EtfMarketState,
    /// RS benchmark symbols that need to be subscribed for live data.
    pub rs_benchmark_symbols: Vec<crate::Security>,
    /// Monotonically increasing batch counter for RS pipeline timestamps.
    /// Ensures all symbols in the same drain_live_updates batch share one
    /// minute_idx, and consecutive batches advance by exactly one minute.
    rs_batch_minute: std::sync::atomic::AtomicI64,
    pub selected_industry_code: Option<String>,
    /// RS1m pipeline runtime
    pub rs_runtime: RSPipelineRuntime,
    /// OpenD connection lifecycle (connection + adapter + normalizer)
    pub opend: OpenDLifecycle,
    pub page: TuiPage,

    pub stock_detail: Option<StockDetailPageState>,
    stock_detail_generation: u64,
    stock_detail_tx: ::std::sync::mpsc::Sender<app_stock_detail::StockDetailEvent>,
    stock_detail_rx: ::std::sync::mpsc::Receiver<app_stock_detail::StockDetailEvent>,
}
impl App {
    pub fn etf_market_has_items(&self) -> bool {
        self.etf_market.has_selectable_rows()
    }
    pub fn selected_etf_index(&self) -> Option<usize> {
        self.etf_market.selected_index()
    }
    /// Start or restart the RS pipeline with a new session.
    pub fn rs_start_session(&mut self, session_id: moo_domain::SessionId) {
        self.rs_runtime.start_session(session_id);
    }

    /// Feed a SymbolView through the RS pipeline.
    /// All events within one drain_live_updates cycle share the same
    /// batch_minute value (advanced by advance_rs_batch()).
    /// Consecutive batches advance by exactly one minute, ensuring
    /// that all symbols from the same real market minute map to the
    /// same (session_date, minute_idx) key.
    pub fn feed_rs_pipeline(&mut self, view: &crate::SymbolView) {
        if !self.rs_runtime.is_session_active() {
            return;
        }
        let Some(quote) = &view.quote else {
            return;
        };
        let security = crate::api::helpers::format_symbol(&view.symbol);

        // Advance the batch minute if this is the first SymbolView of a cycle.
        // Use the App's batch-minute counter so all symbols in one batch share
        // the same timestamp.
        // Cycle within 0..359 (6 hours of trading session) so timestamps
        // always fall within 9:30-15:59 ET regardless of uptime.
        let raw = self
            .rs_batch_minute
            .load(std::sync::atomic::Ordering::Relaxed);
        let batch_minute = raw % 360;

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        let day_start = (now_ms / 86400000) * 86400000;
        // Base at 10:00 AM ET (15:00 UTC) — safely within 9:30-15:59 ET
        let base_ms = day_start + 15 * 3600 * 1000;
        let timestamp_ms = base_ms + batch_minute * 60_000;

        let event = crate::normalizer::NormalizedMarketEvent {
            security,
            sub_type: "BasicQuote".to_string(),
            timestamp_ms: timestamp_ms as u64,
            payload: crate::normalizer::NormalizedPayload::QuoteData {
                last_price: quote.last_price.clone(),
                volume: quote.volume,
                change_rate: quote.change_rate.clone(),
            },
        };
        self.rs_runtime.process_normalized_event(&event);
    }

    /// Advance the batch-minute counter for the RS pipeline.
    /// Called once per drain_live_updates cycle so all SymbolViews processed
    /// in that cycle share the same timestamp.
    pub fn advance_rs_batch(&self) {
        self.rs_batch_minute
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Initialize the RS pipeline with current watchlist symbols.
    /// Must be called after the membership/watchlist is loaded.
    pub fn init_rs_pipeline(&mut self) {
        // Start a session if not already active
        if !self.rs_runtime.is_session_active() {
            // Compute the session date from the current UTC time.
            // Use a simple epoch-day-to-civil-date calculation.
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            let days = now / 86400; // days since 1970-01-01

            // Civil date from days since Unix epoch (algorithm by Howard Hinnant)
            let z = days + 719468;
            let era = if z >= 0 { z } else { z - 146096 } / 146097;
            let doe = z - era * 146097;
            let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
            let y = yoe + era * 400;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let day = doy - (153 * mp + 2) / 5 + 1;
            let month = if mp < 10 { mp + 3 } else { mp - 9 };
            let year = if month <= 2 { y + 1 } else { y };

            let session_id = moo_domain::SessionId::new(moo_domain::MarketDate::new(
                year as i32,
                month as u8,
                day as u8,
            ));
            self.rs_runtime.start_session(session_id);
        }

        // Register QQQ as the benchmark — ensure it's subscribed for events
        let qqq = crate::Security::new(crate::Market::Us, "QQQ");
        if !self.rs_benchmark_symbols.contains(&qqq) {
            self.rs_benchmark_symbols.push(qqq);
        }

        // Collect symbol strings from the model, then add them to the pipeline
        let symbols: Vec<String> = self
            .current_model()
            .map(|model| {
                model
                    .rows
                    .iter()
                    .map(|row| crate::api::helpers::format_symbol(&row.security))
                    .collect()
            })
            .unwrap_or_default();

        for sym_str in symbols {
            if let Ok(sym) = moo_domain::Symbol::parse(&sym_str) {
                if let Ok(bench) = moo_domain::Symbol::parse("QQQ") {
                    self.rs_runtime.add_tracked_symbol(sym, bench);
                }
            }
        }
    }

    /// Stop the RS pipeline and clear all session data.
    pub fn rs_reset(&mut self) {
        self.rs_runtime.reset();
    }

    /// Route a raw market-data event through the full pipeline:
    /// OpenD → Normalizer → BarAggregator (stops at completed bar).
    pub fn ingest_market_data(
        &mut self,
        security: &str,
        sub_type: &str,
        data: &[u8],
    ) -> Option<moo_domain::OneMinuteBar> {
        let normalized = self.opend.process_push_data(security, sub_type, data)?;
        let rollover = self.rs_runtime.aggregate_normalized_event(&normalized)?;
        Some(rollover.bar)
    }

    /// Initialize OpenD lifecycle with config.
    pub fn opend_init(&mut self, config: crate::MooConfig) {
        self.opend.init(config);
    }

    /// Shut down OpenD connection and release resources.
    pub fn opend_shutdown(&mut self) {
        self.opend.shutdown();
    }
    /// Populate core symbol list from daemon diagnostics.
    /// Retains existing quote views for symbols that remain configured.
    pub fn set_core_symbols(&mut self, symbols: Vec<crate::Security>) {
        let mut old_quotes = std::mem::take(&mut self.core_quotes);
        self.core_symbols = symbols;
        for sym in &self.core_symbols {
            let view = old_quotes
                .remove(sym)
                .unwrap_or_else(|| crate::tui::core_symbols::CoreSymbolQuoteView::pending(sym));
            self.core_quotes.insert(sym.clone(), view);
        }
    }
    /// Fetch cached daemon BasicQuote views for core symbols (one-shot).
    /// This populates the panel immediately so it does not wait for the next push event.
    pub fn refresh_core_quotes(&mut self) {
        for security in self.core_symbols.clone() {
            match self.client.load_cached_symbol_view(security) {
                Ok(view) => {
                    self.update_core_quote(&view);
                }
                Err(err) => {
                    tracing::warn!(?err, "failed to fetch cached core symbol view");
                }
            }
        }
    }
    /// Set the initial current group before the first load.
    /// Must be called before `run()` or `load_initial()`.
    pub fn set_initial_group(&mut self, group: Option<String>) {
        self.current_group = group;
    }
    /// Apply preferences to local TUI state before initial load.
    /// `cli_group_override` is `Some` when `--group` or `--all` was used;
    /// if `Some`, it takes precedence over the persisted `last_group`.
    pub fn apply_preferences(
        &mut self,
        prefs: &TuiUiPreferences,
        cli_group_override: Option<Option<String>>,
    ) {
        // Diagnostics are hidden on startup; `s` toggles them on demand.
        self.show_status = false;
        // Group precedence: CLI > prefs > default (All = None)
        if let Some(cli_group) = cli_group_override {
            self.current_group = cli_group;
        } else {
            self.current_group = prefs.last_group.clone();
        }
    }
    /// Build a `TuiUiPreferences` from current app state.
    pub fn current_ui_preferences(&self) -> TuiUiPreferences {
        TuiUiPreferences {
            version: CURRENT_TUI_PREFS_VERSION,
            show_status: self.show_status,
            show_detail: self.show_detail,
            last_group: self.current_group.clone(),
        }
    }
    pub fn load_initial(&mut self) {
        self.startup_generation = self.startup_generation.wrapping_add(1).max(1);
        self.state = ScreenState::Loading;
        self.startup_worker = Some(StartupWorker::start(
            self.startup_generation,
            self.client.clone(),
            self.current_group.clone(),
        ));
        self.startup_retry_at = None;
        tracing::info!(
            generation = self.startup_generation,
            attempt = self.startup_retry_attempt.saturating_add(1),
            elapsed_ms = self.process_started_at.elapsed().as_millis(),
            wait_kind = "background_ipc_wait",
            "TUI startup tasks scheduled"
        );
    }

    fn drain_startup_events(&mut self) -> bool {
        let mut changed = false;
        let mut events = Vec::new();
        if let Some(worker) = &self.startup_worker {
            if worker.generation() != self.startup_generation {
                return false;
            }
            loop {
                match worker.try_recv() {
                    Ok(event) => events.push(event),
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
                        self.refresh_membership(
                            crate::tui::watchlist_membership::MembershipRefreshReason::Startup,
                        );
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
                        }
                        Err(error) => self.etf_market.error = Some(error),
                    }
                    self.etf_market.loading = false;
                    self.etf_market.update_rank_movements();
                }
                StartupEvent::Complete => self.startup_worker = None,
            }
        }
        if self.startup_worker.is_none()
            && self
                .startup_retry_at
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.load_initial();
            changed = true;
        }
        changed
    }
    /// Refresh the Watchlist group list if empty and daemon is expected to have data now.
    /// Uses a dedicated groups-only IPC call (does not load membership).
    /// Runs from the main event loop with bounded retry.
    pub(super) fn refresh_groups_if_empty(&mut self) {
        if self.group_refresh_in_flight {
            return;
        }
        if self
            .group_picker
            .as_ref()
            .is_some_and(|p| p.items.len() > 1)
        {
            return;
        }
        let now = Instant::now();
        let backoff = if self.group_refresh_generation == 0 {
            Duration::ZERO
        } else {
            Duration::from_secs(2)
        };
        if self
            .group_refresh_last_attempt
            .is_some_and(|last| now.duration_since(last) < backoff)
        {
            return;
        }
        self.group_refresh_generation = self.group_refresh_generation.wrapping_add(1).max(1);
        self.group_refresh_in_flight = true;
        self.group_refresh_last_attempt = Some(now);
        let gen = self.group_refresh_generation;
        let result = self.client.fetch_groups();
        if gen != self.group_refresh_generation {
            self.group_refresh_in_flight = false;
            return;
        }
        self.group_refresh_in_flight = false;
        if let Ok(view) = result {
            let picker = crate::tui::model::build_group_picker(Some(&view), None);
            if picker.items.len() > 1 {
                self.group_picker = Some(picker);
                self.reconcile_group_list_after_refresh();
            }
        }
    }

    /// Emit RS health snapshot if MOO_RS_HEALTH_LOG=1, throttled to every 60s.
    fn maybe_emit_rs_health(&self, now: Instant, next_health_at: &mut Option<Instant>) {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let enabled =
            *ENABLED.get_or_init(|| std::env::var("MOO_RS_HEALTH_LOG").as_deref() == Ok("1"));
        if !enabled {
            return;
        }
        let threshold = next_health_at.unwrap_or(now);
        if now < threshold {
            return;
        }
        // First emission after 5s, then every 60s
        let interval = if next_health_at.is_none() {
            Duration::from_secs(5)
        } else {
            Duration::from_secs(60)
        };
        *next_health_at = Some(now + interval);
        let snapshot = self.rs_runtime.health_snapshot();
        // Use eprintln! because tracing subscriber is not initialized in TUI
        eprintln!("\n{}", snapshot);
    }

    pub fn run<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> ::std::io::Result<()> {
        let first_frame_started = Instant::now();
        terminal.draw(|frame| render::draw(frame, self))?;
        crate::performance::record(
            crate::performance::Metric::StartupFirstFrame,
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
        self.load_initial();
        let mut next_health_at: Option<Instant> = None;
        loop {
            let now = Instant::now();
            self.maybe_emit_rs_health(now, &mut next_health_at);
            self.sync_status_to_last_error(now);
            self.clear_expired_status(Instant::now());
            self.drain_startup_events();
            self.drain_membership_refresh();
            self.drain_group_activation();
            self.drain_live_updates();
            self.refresh_groups_if_empty();
            let frame_timer =
                crate::performance::Timer::start(crate::performance::Metric::FrameRender);
            terminal.draw(|frame| render::draw(frame, self))?;
            frame_timer.finish();
            let poll_timeout = self.main_poll_timeout_at(Instant::now());
            if event::poll(poll_timeout)? {
                if let Event::Key(key) = event::read()? {
                    let action = crate::tui::input::map_key_event(
                        key,
                        self.picker_open(),
                        self.show_help,
                        self.manual_add_open(),
                    );

                    if let Some(action) = action {
                        if self.apply(action) {
                            return Ok(());
                        }
                    }
                }
            }
            self.drain_live_updates();
            self.refresh_market_breadth_if_due();
        }
    }
    pub fn detail_visible_body_rows(&self) -> usize {
        self.detail_visible_body_rows.get()
    }
    pub fn set_detail_visible_body_rows(&self, rows: usize) {
        self.detail_visible_body_rows.set(rows);
    }
    pub fn set_industry_constituent_visible_rows(&self, rows: usize) {
        self.industry_constituent_visible_rows.set(rows);
    }
    pub fn socket_path(&self) -> &str {
        self.client.socket_path()
    }
    pub fn live_event_diagnostics_snapshot(&self) -> LiveEventDiagnosticsSnapshot {
        self.live_event_diagnostics.snapshot_at(Instant::now())
    }
    pub fn live_session_health(&self) -> crate::tui::live_diagnostics::LiveSessionHealth {
        self.live_event_diagnostics_snapshot().health
    }
    pub fn drain_live_updates_for_probe(&mut self) -> bool {
        self.drain_live_updates()
    }
    pub fn set_visible_group_viewport_width(&self, width: usize) {
        self.visible_group_viewport_width.set(width.max(1));
    }
    pub(super) fn main_poll_timeout_at(&self, _now: Instant) -> Duration {
        LIVE_UPDATE_POLL_INTERVAL
    }
    #[allow(dead_code)]
    pub(crate) fn active_runtime_identity(&self) -> (u64, u64, u64) {
        (self.app_id, self.live_session_generation, 0)
    }
    pub(super) fn selected_security(&self) -> Option<crate::Security> {
        if self.main_panel_focus == MainPanelFocus::EtfBenchmark {
            return None;
        }
        let rows = self.visible_rows();
        let row = rows.get(self.selected())?;
        Some(row.security.clone())
    }
}
#[cfg(test)]
#[path = "app_group_picker_tests.rs"]
mod app_group_picker_tests;
#[cfg(test)]
#[path = "app_live_tests.rs"]
mod app_live_tests;
#[cfg(test)]
#[path = "app_load_tests.rs"]
mod app_load_tests;
#[cfg(test)]
#[path = "app_status_help_tests.rs"]
mod app_status_help_tests;

#[cfg(test)]
#[path = "app_test_fixtures.rs"]
mod app_test_fixtures;
#[cfg(test)]
#[path = "app_transition_tests.rs"]
mod app_transition_tests;
