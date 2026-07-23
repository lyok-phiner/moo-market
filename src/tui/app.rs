use super::{
    data_integrity::DataIntegrity,
    etf_market::EtfMarketState,
    ipc::{TuiIpcClient, TuiLiveUpdates},
    live_diagnostics::{LiveEventDiagnostics, LiveEventDiagnosticsSnapshot},
    market_breadth::{MarketBreadthState, MarketBreadthWorkflow},
    membership_refresh::MembershipRefreshWorker,
    model::{DetailScroll, GroupPickerState, LoadedViewModel, MainPanelFocus, WatchlistContext},
    model::{StockDetailPageState, TuiPage},
    period_rank::{PeriodRankPanelState, PeriodRankWorkflow, RankMovement, RANK_REFRESH_INTERVAL},
    preferences::{TuiUiPreferences, CURRENT_TUI_PREFS_VERSION},
    price_flash::PriceFlashState,
    relative_strength::RelativeStrengthFeatureState,
    relative_strength::{
        benchmark_config_from_indicator, compute_membership_version, compute_plan_input_identity,
        compute_validation_status, plan_rs_requests, BenchmarkConfig, BenchmarkMembershipState,
        BenchmarkSeriesCache, BenchmarkValidationStatus, RsPlanInputIdentity, RsRequestPlan,
        RsRequestPlanningStatus,
    },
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
use crossterm::event::{self, Event};
use ratatui::{backend::Backend, Terminal};
use std::time::{Duration, Instant};
const LIVE_UPDATE_POLL_INTERVAL: Duration = Duration::from_millis(100);
#[path = "app_accessors.rs"]
mod app_accessors;
#[path = "app_actions.rs"]
mod app_actions;
#[path = "app_benchmark_picker.rs"]
mod app_benchmark_picker;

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
#[path = "app_rank.rs"]
mod app_rank;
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
    pub benchmark_diag: crate::tui::benchmark_diagnostics::BenchmarkDiagSink,
    client: TuiIpcClient,
    show_status: bool,
    show_detail: bool,
    show_help: bool,
    show_rs_inspector: bool,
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
    pub benchmark_picker: Option<crate::tui::model::BenchmarkPickerState>,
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
    period_rank: PeriodRankWorkflow,
    period_rank_next_refresh_at: Option<Instant>,
    period_rank_selection: Option<crate::Security>,
    period_rank_selection_index: Option<usize>,
    period_rank_refresh_in_flight: bool,
    main_panel_focus: MainPanelFocus,
    core_symbols: Vec<crate::Security>,
    core_quotes:
        std::collections::HashMap<crate::Security, crate::tui::core_symbols::CoreSymbolQuoteView>,

    relative_strength: RelativeStrengthFeatureState,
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
    did_emit_request_planned_qqq: bool,
    last_ipc_plan_generation: u64,
    benchmark_validation_generation: u64,
    benchmark_validation_in_flight: bool,
    daemon_status: Option<crate::daemon::DaemonStatus>,
    live_session_generation: u64,
    #[allow(dead_code)]
    pub(crate) last_live_ingest_timestamp_ms: Option<u128>,
    #[allow(dead_code)]
    pub(crate) last_history_ingest_timestamp_ms: Option<u128>,
    market_breadth: MarketBreadthWorkflow,
    us_industry_monitor: IndustryMonitorWorkflow,
    pub etf_market: EtfMarketState,
    pub benchmark_config: Option<BenchmarkConfig>,
    pub benchmark_validation_status: BenchmarkValidationStatus,
    pub benchmark_series_cache: BenchmarkSeriesCache,
    pub rs_plan_status: RsRequestPlanningStatus,
    pub rs_active_plan: Option<RsRequestPlan>,
    #[allow(dead_code)]
    rs_subject_universe_generation: u64,
    rs_plan_generation: u64,
    pub benchmark_assignment_generation: u64,
    rs_plan_in_flight: bool,
    rs_plan_last_identity: Option<RsPlanInputIdentity>,
    last_ensure_rs_payload_hash: Option<u64>,
    pub selected_industry_code: Option<String>,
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
        self.revalidate_benchmark_config();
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
                StartupEvent::Rank(result) => {
                    let now = Instant::now();
                    match result {
                        Ok(result) => self.commit_period_rank_success(result, now),
                        Err(error) => self.period_rank.record_error(error),
                    }
                    self.period_rank_next_refresh_at = Some(now + RANK_REFRESH_INTERVAL);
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
                    // Benchmark assignments are loaded before startup workers complete.
                    // Revalidate and publish the same authoritative config once ETF
                    // membership is available so watchlist rendering can resolve them.
                    self.revalidate_benchmark_config();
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
    /// Set the parsed benchmark config and re-validate.
    /// If conversion fails, status becomes Invalid with typed errors.
    pub fn set_benchmark_config_from_indicator(
        &mut self,
        indicator: &crate::config::RelativeStrengthIndicatorConfig,
    ) {
        match benchmark_config_from_indicator(indicator) {
            Ok(cfg) => {
                self.benchmark_config = Some(cfg);
                self.revalidate_benchmark_config();
            }
            Err(_conversion_errors) => {
                self.benchmark_validation_status = BenchmarkValidationStatus::Invalid {
                    config_generation: 0,
                    errors: Vec::new(),
                };
            }
        }
    }

    /// Rebuild the RS request plan from current benchmark validation state.
    /// Rebuild the RS request plan with publication-time fencing.
    pub fn rebuild_rs_plan(&mut self) {
        if self.rs_plan_in_flight {
            return;
        }
        // Get eligible subjects (non-ETF RS universe).
        let subjects: std::collections::BTreeSet<crate::Security> = self
            .membership
            .ready_symbols()
            .map(|s| s.into_iter().collect())
            .unwrap_or_default();
        let etf_set = self.etf_market.member_set();
        let subjects: std::collections::BTreeSet<_> = subjects
            .into_iter()
            .filter(|s| !etf_set.contains(s))
            .collect();

        let validated = match &self.benchmark_validation_status {
            BenchmarkValidationStatus::Valid { snapshot } => Some(snapshot),
            _ => None,
        };

        // Capture input identity BEFORE planning for publication-time fencing.
        let captured_identity = validated.map(|v| compute_plan_input_identity(&subjects, v));

        // Check cache: same identity as last published -> no-op.
        if captured_identity.is_some() && captured_identity == self.rs_plan_last_identity {
            return;
        }

        self.rs_subject_universe_generation =
            self.rs_subject_universe_generation.wrapping_add(1).max(1);

        let plan_gen = self.rs_plan_generation;
        self.rs_plan_in_flight = true;

        let status = plan_rs_requests(&subjects, validated, plan_gen);
        if let RsRequestPlanningStatus::Ready(ref plan) = status {
            for assignment in plan.subjects.values() {
                crate::tui::diagnostics::emit(
                    "plan_update",
                    Some(format!(
                        "subject={} benchmark={} generation={} trace_id={}",
                        crate::api::helpers::format_symbol(&assignment.subject),
                        crate::api::helpers::format_symbol(&assignment.benchmark),
                        plan.plan_generation,
                        crate::tui::diagnostics::trace_id(
                            &crate::api::helpers::format_symbol(&assignment.subject),
                            &crate::api::helpers::format_symbol(&assignment.benchmark),
                            self.benchmark_assignment_generation,
                        )
                    )),
                );
            }
        }
        crate::tui::diagnostics::emit("plan_update", Some(format!("generation={plan_gen}")));

        self.rs_plan_in_flight = false;

        let current_identity = validated.map(|v| compute_plan_input_identity(&subjects, v));
        if current_identity != captured_identity {
            return;
        }

        match &status {
            RsRequestPlanningStatus::Ready(plan) => {
                self.rs_plan_last_identity = captured_identity;
                self.rs_active_plan = Some(plan.clone());
            }
            _ => {
                self.rs_active_plan = None;
            }
        }
        if let crate::tui::relative_strength::RsRequestPlanningStatus::Ready(ref plan) = status {
            use crate::tui::benchmark_diagnostics::BenchmarkDiagEvent;
            for bench in &plan.unique_benchmarks {
                self.benchmark_diag
                    .emit(&BenchmarkDiagEvent::RequestPlanned {
                        security: crate::api::helpers::format_symbol(bench),
                        plan_generation: plan.plan_generation,
                    });
            }
        }
        self.rs_plan_status = status;
    }

    /// Timer-driven retry for benchmark history requests.
    pub fn retry_benchmark_requests(&mut self) {
        use crate::tui::benchmark_diagnostics::BenchmarkDiagEvent;
        let now = Instant::now();
        let required: std::collections::BTreeSet<crate::Security> = self
            .rs_active_plan
            .as_ref()
            .map(|p| p.unique_benchmarks.clone())
            .unwrap_or_default();
        // Emit RequestPlanned for QQQ (default benchmark) exactly once.
        if !self.did_emit_request_planned_qqq {
            self.did_emit_request_planned_qqq = true;
            let plan_generation = if self.last_ipc_plan_generation > 0 {
                self.last_ipc_plan_generation
            } else {
                self.rs_plan_generation.max(1)
            };
            self.benchmark_diag
                .emit(&BenchmarkDiagEvent::RequestPlanned {
                    security: "US.QQQ".to_string(),
                    plan_generation,
                });
        }
        for sec in &required {
            self.benchmark_diag
                .emit(&BenchmarkDiagEvent::RequestPlanned {
                    security: crate::api::helpers::format_symbol(sec),
                    plan_generation: self.rs_plan_generation,
                });
        }
        let mut to_retry = Vec::new();
        for (sec, entry) in &self.benchmark_series_cache.entries {
            if !required.contains(sec) {
                continue;
            }
            match &entry.status {
                e if matches!(
                    e,
                    crate::tui::relative_strength::BenchmarkSeriesStatus::Error(
                        crate::tui::relative_strength::BenchmarkSeriesError::TemporaryUnavailable
                            | crate::tui::relative_strength::BenchmarkSeriesError::NoData
                    )
                ) && now >= entry.retry.next_retry_at =>
                {
                    to_retry.push(sec.clone());
                }
                _ => {}
            }
        }
        let has_retry = !to_retry.is_empty();
        for sec in &to_retry {
            use crate::tui::benchmark_diagnostics::BenchmarkDiagEvent;
            self.benchmark_diag.emit(&BenchmarkDiagEvent::RetryIssued {
                security: crate::api::helpers::format_symbol(sec),
                generation: self
                    .benchmark_series_cache
                    .request_generation
                    .wrapping_add(1)
                    .max(1),
            });
            self.benchmark_series_cache.mark_loading(sec);
        }
        // Sync cache with plan benchmarks when there are retries.
        // Initial plan benchmark loading is handled by the live thread
        // via plan_benchmarks in start_live_watchlist_updates.
        if has_retry {
            if let Some(ref plan) = self.rs_active_plan.clone() {
                let diff = self
                    .benchmark_series_cache
                    .compute_request_diff(&plan.unique_benchmarks);
                for s in &diff.to_request {
                    self.benchmark_series_cache.mark_loading(s);
                }
            }
            self.restart_live_updates_for_current_model();
        }
    }

    /// Re-validate benchmark config against current ETF membership.
    pub fn revalidate_benchmark_config(&mut self) {
        if self.benchmark_validation_in_flight {
            return;
        }
        let cfg = self
            .benchmark_config
            .clone()
            .unwrap_or_else(|| BenchmarkConfig {
                default_benchmark: crate::Security::new(crate::Market::Us, "QQQ"),
                overrides: std::collections::BTreeMap::new(),
            });
        let members: std::collections::BTreeSet<crate::Security> =
            self.etf_market.members.iter().cloned().collect();
        let version = compute_membership_version(&members);
        let mstate = if members.is_empty() && self.etf_market.loading {
            BenchmarkMembershipState::Loading
        } else {
            BenchmarkMembershipState::Ready { members, version }
        };
        self.benchmark_validation_generation =
            self.benchmark_validation_generation.wrapping_add(1).max(1);
        let validation_gen = self.benchmark_validation_generation;
        self.benchmark_validation_in_flight = true;
        let current_gen = match &self.benchmark_validation_status {
            BenchmarkValidationStatus::Valid { snapshot } => snapshot.config_generation + 1,
            s => match s {
                BenchmarkValidationStatus::WaitingForMembership {
                    config_generation, ..
                }
                | BenchmarkValidationStatus::Invalid {
                    config_generation, ..
                } => *config_generation + 1,
                _ => 1,
            },
        };
        let new_status = compute_validation_status(&cfg, current_gen, &mstate, validation_gen);
        if validation_gen != self.benchmark_validation_generation {
            self.benchmark_validation_in_flight = false;
            return;
        }
        self.benchmark_validation_in_flight = false;
        let prev_gen = match &self.benchmark_validation_status {
            BenchmarkValidationStatus::Valid { snapshot } => snapshot.config_generation,
            s => match s {
                BenchmarkValidationStatus::WaitingForMembership {
                    config_generation, ..
                }
                | BenchmarkValidationStatus::Invalid {
                    config_generation, ..
                } => *config_generation,
                _ => 0,
            },
        };
        let ready_transition = matches!(
            (&self.benchmark_validation_status, &new_status),
            (
                BenchmarkValidationStatus::WaitingForMembership { .. },
                BenchmarkValidationStatus::Valid { .. }
            )
        );
        if ready_transition || current_gen > prev_gen {
            self.benchmark_validation_status = new_status;
        }
        self.rs_plan_generation = self.rs_plan_generation.wrapping_add(1).max(1);
        self.rebuild_rs_plan();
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
        loop {
            self.sync_status_to_last_error(Instant::now());
            self.clear_expired_status(Instant::now());
            self.drain_startup_events();
            self.drain_membership_refresh();
            self.drain_group_activation();
            self.drain_live_updates();
            self.retry_benchmark_requests();
            self.refresh_groups_if_empty();
            let frame_timer =
                crate::performance::Timer::start(crate::performance::Metric::FrameRender);
            terminal.draw(|frame| render::draw(frame, self))?;
            frame_timer.finish();
            let poll_timeout = self.main_poll_timeout_at(Instant::now());
            if event::poll(poll_timeout)? {
                if let Event::Key(key) = event::read()? {
                    let action = crate::tui::input::map_key_event_with_benchmark_picker(
                        key,
                        self.picker_open(),
                        self.benchmark_picker_open(),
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
            self.refresh_period_rank_if_due();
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
    pub fn show_rs_inspector(&self) -> bool {
        self.show_rs_inspector
    }

    #[allow(dead_code)]
    pub(crate) fn active_runtime_identity(&self) -> (u64, u64, u64) {
        (
            self.app_id,
            self.live_session_generation,
            self.relative_strength.feature_state_id(),
        )
    }
    pub(super) fn selected_security(&self) -> Option<crate::Security> {
        if self.main_panel_focus == MainPanelFocus::PeriodRank {
            return self.selected_rank_security();
        }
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
#[path = "app_rank_tests.rs"]
mod app_rank_tests;

#[cfg(test)]
#[path = "app_status_help_tests.rs"]
mod app_status_help_tests;

#[cfg(test)]
#[path = "app_test_fixtures.rs"]
mod app_test_fixtures;
#[cfg(test)]
#[path = "app_transition_tests.rs"]
mod app_transition_tests;
