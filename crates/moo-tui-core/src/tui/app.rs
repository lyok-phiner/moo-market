use super::{
    data::TuiStore,
    data_integrity::DataIntegrity,
    etf_market::EtfMarketState,
    ipc::{TuiIpcClient, TuiLiveUpdates},
    live_diagnostics::{LiveEventDiagnostics, LiveEventDiagnosticsSnapshot},
    market_breadth::{MarketBreadthState, MarketBreadthWorkflow},
    membership_refresh::MembershipRefreshWorker,
    model::{
        BenchmarkPickerState, ChartSymbolPickerState, DetailScroll, GroupPickerState,
        LoadedViewModel, MainPanelFocus, WatchlistContext,
    },
    model::{StockDetailPageState, TuiPage},
    preferences::{TuiUiPreferences, CURRENT_TUI_PREFS_VERSION},
    price_flash::PriceFlashState,
    reorder_worker::{PendingReorder, ReorderCommand, ReorderOutcome},
    startup::StartupWorker,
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
use moo::app::opend_lifecycle::OpenDLifecycle;
use moo::app::runtime::rs_trace;
use moo::app::runtime::RSPipelineRuntime;
use std::time::{Duration, Instant};

#[path = "app_accessors.rs"]
mod app_accessors;
#[path = "app_actions.rs"]
mod app_actions;
#[path = "app_detail_scroll.rs"]
mod app_detail_scroll;
#[path = "app_draw_scheduler.rs"]
mod app_draw_scheduler;
#[path = "app_etf_market.rs"]
mod app_etf_market;
#[path = "app_event_loop.rs"]
mod app_event_loop;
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
#[path = "app_rs_pipeline.rs"]
mod app_rs_pipeline;
#[path = "app_status.rs"]
mod app_status;
#[path = "app_stock_detail.rs"]
mod app_stock_detail;
#[path = "app_us_industry.rs"]
mod app_us_industry;
#[path = "app_visible_groups.rs"]
mod app_visible_groups;
#[path = "app_warm_bootstrap.rs"]
mod app_warm_bootstrap;
#[derive(Debug, Clone, PartialEq)]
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
type PixelRendererSlot =
    std::cell::RefCell<Option<crate::tui::watchlist_charts::pixel_renderer::KittyPixelRenderer>>;

/// 000P.5: the active watchlist group must always be a CUSTOM group. The
/// system "All" group (any casing, or the localized 全部) is never a valid
/// active group — returning `None` lets the daemon's configured custom group
/// take over instead of silently substituting the full universe.
pub(crate) fn sanitize_watchlist_group(group: Option<String>) -> Option<String> {
    group.filter(|name| {
        let trimmed = name.trim();
        !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("all")
            && !trimmed.eq_ignore_ascii_case("全部")
    })
}

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RsStaticCounters {
    pub selected_computes: u32,
    pub unrelated_computes: u32,
    pub full_hydration: u32,
    pub runtime_rebuilds: u32,
    pub whole_store_operations: u32,
    pub global_cache_clears: u32,
    pub membership_restarts: u32,
    pub startup_generation_changes: u32,
    pub intraday_rebuilds: u32,
}

pub struct App {
    client: TuiIpcClient,
    request_timeout: std::time::Duration,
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
    pub(crate) group_picker: Option<GroupPickerState>,
    benchmark_picker: Option<BenchmarkPickerState>,
    /// P234 — chart slot symbol picker (shared for Slot A and Slot B).
    pub(crate) chart_symbol_picker: Option<ChartSymbolPickerState>,
    rs_policy_generation: u64,
    state: ScreenState,
    process_started_at: Instant,
    first_frame_recorded: bool,
    startup_generation: u64,
    /// Generation fencing for RS hydration independent of application startup
    /// and timeline/live-session generations.
    rs_hydration_generation: u64,
    startup_worker_is_rs_only: bool,
    startup_worker: Option<StartupWorker>,
    initial_load_started: bool,
    startup_retry_attempt: u32,
    startup_retry_at: Option<Instant>,
    manual_add_input: Option<String>,
    manual_add_restore_focus: Option<MainPanelFocus>,
    live_updates: Option<TuiLiveUpdates>,
    #[allow(dead_code)]
    pub(crate) data_store: TuiStore,
    pub(crate) candle_universe: moo_domain::CandleChartUniverse,
    pub(crate) kitty_pixel_renderer: PixelRendererSlot,
    pub(crate) candle_pixel_renderer: std::cell::RefCell<
        Option<crate::tui::watchlist_charts::candle_pixel_renderer::CandleKittyPixelRenderer>,
    >,
    /// RS1m chart: separate instance of the same pixel renderer type.
    pub(crate) rs_kitty_pixel_renderer: PixelRendererSlot,
    /// 000P.5: RS render-model cache — rebuild the series/model/raster only
    /// when the snapshot revision or viewport changes (never per frame).
    pub(crate) rs_render_cache:
        std::cell::RefCell<crate::tui::watchlist_charts::rs_render_cache::RsRenderCache>,
    #[allow(dead_code)]
    pub(crate) timeline_widget_cache:
        std::cell::RefCell<crate::tui::presentation::timeline::TimelineWidgetCache>,
    pub(crate) active_custom_group_members: std::collections::HashSet<moo::Security>,
    live_event_diagnostics: LiveEventDiagnostics,
    latest_live_rs_recompute_outcome: Option<LiveRsRecomputeOutcome>,
    latest_live_rs_lifecycle_invalidation: Option<crate::tui::data::TimelineStatusInput>,
    data_integrity: DataIntegrity,
    price_flash: PriceFlashState,
    main_panel_focus: MainPanelFocus,
    core_symbols: Vec<moo::Security>,
    core_quotes:
        std::collections::HashMap<moo::Security, crate::tui::core_symbols::CoreSymbolQuoteView>,
    /// Last selected timeline symbol synchronized into the presentation store.
    /// Selection is a state transition, not a per-loop heartbeat.
    pub(crate) last_synced_timeline_symbol: Option<moo::Security>,
    /// Last quote payload accepted from IPC. This bounded, session-scoped
    /// cache lets duplicate pushes be diagnosed without re-running RS, ETF,
    /// row, and detail work for an unchanged snapshot.
    pub(crate) last_symbol_quotes: std::collections::HashMap<moo::Security, Option<moo::QuoteView>>,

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
    daemon_status: Option<moo_daemon_models::DaemonStatus>,
    live_session_generation: u64,
    #[allow(dead_code)]
    pub(crate) last_live_ingest_timestamp_ms: Option<u128>,
    #[allow(dead_code)]
    pub(crate) last_history_ingest_timestamp_ms: Option<u128>,
    market_breadth: MarketBreadthWorkflow,
    us_industry_monitor: IndustryMonitorWorkflow,
    pub etf_market: EtfMarketState,
    /// RS benchmark symbols that need to be subscribed for live data.
    pub rs_benchmark_symbols: Vec<moo::Security>,
    /// Canonical RS benchmark symbols required but absent from the feed set.
    /// Populated by `init_rs_pipeline`; non-empty means explicit degradation.
    pub rs_benchmark_missing: Vec<String>,
    pub(crate) rs_policy: moo_domain::RsBenchmarkPolicy,
    #[allow(dead_code)]
    pub(crate) rs_policy_persisted: bool,
    pub(crate) rs_policy_inconsistent: bool,
    #[cfg(test)]
    pub(crate) rs_static_counters: RsStaticCounters,
    #[cfg(test)]
    pub(crate) rs_inject_persistence_failure: bool,
    #[cfg(test)]
    pub(crate) rs_inject_rollback_failure: bool,
    #[cfg(test)]
    pub(crate) rs_inject_commit_failure: bool,
    pub selected_industry_code: Option<String>,
    /// RS1m pipeline runtime
    pub rs_runtime: RSPipelineRuntime,
    /// P200 — explicit dual-slot chart binding state owned by App.
    pub chart_view: crate::tui::chart_view::ChartViewState,
    /// OpenD connection lifecycle (connection + adapter + normalizer)
    pub opend: OpenDLifecycle,
    pub page: TuiPage,

    pub stock_detail: Option<StockDetailPageState>,
    stock_detail_generation: u64,
    stock_detail_tx: ::std::sync::mpsc::Sender<app_stock_detail::StockDetailEvent>,
    stock_detail_rx: ::std::sync::mpsc::Receiver<app_stock_detail::StockDetailEvent>,
}
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiveRsRecomputeOutcome {
    Installed,
    TrackedSnapshotMissing,
    BenchmarkSnapshotMissing,
    TrackedAnchorMissing,
    BenchmarkAnchorMissing,
    TrackedFormingMissing,
    BenchmarkFormingMissing,
    FormingMinuteMismatch,
    SessionMismatch,
    BenchmarkUnresolved,
    ComputeRejected,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiveRsSupportReason {
    LiveCurrent,
    LifecycleInvalidated,
    StaleProvenanceSuppressed,
    BenchmarkNotReady,
    ComputeRejected,
    WaitingForLiveInputs,
    Reconnecting,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LiveRsSupportSnapshot {
    pub health: crate::tui::live_diagnostics::LiveSessionHealth,
    pub reason: LiveRsSupportReason,
    pub symbol: Option<moo_domain::Symbol>,
    pub benchmark: Option<moo_domain::Symbol>,
    pub live_envelope_present: bool,
    pub live_tail_present: bool,
    pub recompute_outcome: Option<LiveRsRecomputeOutcome>,
}

impl App {
    /// One-shot: emit `chart_first_render` once the selected symbol's
    /// timeline chart has a ready snapshot with points on screen.
    pub fn emit_chart_first_render_if_ready(&mut self) {
        // BUGFIX-B05: first useful render = the first draw of a loaded
        // watchlist (ScreenState::Loaded), emitted once.
        if matches!(self.state, ScreenState::Loaded { .. }) {
            crate::tui::startup_trace::emit_first_useful_render();
        }
        crate::tui::startup_trace::emit_chart_first_render(&self.data_store);
    }

    pub fn etf_market_has_items(&self) -> bool {
        self.etf_market.has_selectable_rows()
    }
    pub fn selected_etf_index(&self) -> Option<usize> {
        self.etf_market.selected_index()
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
    pub fn opend_init(&mut self, config: moo::MooConfig) {
        self.opend.init(config);
    }

    /// Shut down OpenD connection and release resources.
    pub fn opend_shutdown(&mut self) {
        self.opend.shutdown();
    }
    /// Populate core symbol list from daemon diagnostics.
    /// Retains existing quote views for symbols that remain configured.
    pub fn set_core_symbols(&mut self, symbols: Vec<moo::Security>) {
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
        self.current_group = sanitize_watchlist_group(group);
    }
    /// Apply preferences to local TUI state before initial load.
    /// `cli_group_override` is `Some` when `--group` was used;
    /// if `Some`, it takes precedence over the persisted `last_group`.
    pub fn apply_preferences(
        &mut self,
        prefs: &TuiUiPreferences,
        cli_group_override: Option<Option<String>>,
    ) {
        // Diagnostics are hidden on startup; `s` toggles them on demand.
        self.show_status = false;
        // Group precedence: CLI > preferences > explicit empty custom-group state.
        // 000P.5: the active group must always be a CUSTOM group — the system
        // "All" group (any casing) is never a valid active group.
        if let Some(cli_group) = cli_group_override {
            self.current_group = sanitize_watchlist_group(cli_group);
        } else {
            self.current_group = sanitize_watchlist_group(prefs.last_group.clone());
        }
    }
    /// Build a `TuiUiPreferences` from current app state.
    pub fn current_ui_preferences(&self) -> TuiUiPreferences {
        TuiUiPreferences {
            version: CURRENT_TUI_PREFS_VERSION,
            show_status: self.show_status,
            show_detail: self.show_detail,
            last_group: self.current_group.clone(),
            rs_benchmark: None,
        }
    }
    pub fn load_initial(&mut self) {
        tracing::info!(
            target = "lifecycle",
            stage = "LOAD_INITIAL_BEGIN",
            generation = self.startup_generation,
            worker_present = self.startup_worker.is_some(),
            live_present = self.live_updates.is_some(),
            "TUI_SESSION"
        );
        // A reload/re-entry starts a fresh session-local lifecycle. Drop the
        // previous worker and live receiver before publishing the new
        // generation; otherwise a completed old worker can be consumed after
        // the new load, while a stale ETF loading/in-flight state can block
        // the only completion path forever.
        if self.startup_worker.is_some() {
            tracing::info!(
                target = "lifecycle",
                stage = "STARTUP_WORKER_DROP",
                generation = self.startup_generation,
                "TUI_SESSION"
            );
        }
        self.startup_worker = None;
        self.startup_worker_is_rs_only = false;
        self.stop_live_updates();
        self.etf_market.loading = true;
        self.etf_market.error = None;
        self.group_refresh_in_flight = false;
        self.initial_load_started = true;
        self.startup_generation = self.startup_generation.wrapping_add(1).max(1);
        tracing::info!(
            target = "lifecycle",
            stage = "LOAD_INITIAL_RESET_END",
            generation = self.startup_generation,
            "TUI_SESSION"
        );
        self.state = ScreenState::Loading;
        if app_warm_bootstrap::try_warm_bootstrap(self) {
            return;
        }
        self.rs_hydration_generation = self.startup_generation;
        self.startup_worker_is_rs_only = false;
        tracing::info!(
            target = "lifecycle",
            stage = "STARTUP_WORKER_BEGIN",
            generation = self.rs_hydration_generation,
            "TUI_SESSION"
        );
        self.startup_worker = Some(StartupWorker::start(
            self.rs_hydration_generation,
            self.client.clone(),
            self.current_group.clone(),
            self.request_timeout,
            self.rs_policy.clone(),
            self.rs_policy_generation,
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

    pub fn initialize_graphics(&self) {
        let capability_query = crate::tui::startup_trace::milestone_begin("CAPABILITY_QUERY_BEGIN");
        // BUGFIX-B05: bound the terminal capability query.  The ratatui-image
        // default query timeout is 2s per step; terminals that do not answer
        // (script/pty, slow SSH, tmux without passthrough) would otherwise
        // block the first frame for seconds.  A 120ms query only costs real
        // Kitty/iTerm2 terminals a few ms of answer latency and falls back to
        // the unicode renderer when unanswered.
        let options = ratatui_image::picker::cap_parser::QueryStdioOptions {
            timeout: std::time::Duration::from_millis(120),
            ..Default::default()
        };
        let picker = ratatui_image::picker::Picker::from_query_stdio_with_options(options).ok();
        capability_query.end();
        crate::tui::startup_trace::milestone("CAPABILITY_QUERY_END");
        // RS1m chart: separate instance of the same pixel renderer type.
        let make_pixel =
            crate::tui::watchlist_charts::pixel_renderer::KittyPixelRenderer::from_picker;
        *self.kitty_pixel_renderer.borrow_mut() = picker.clone().and_then(make_pixel);
        *self.candle_pixel_renderer.borrow_mut() = picker.clone().and_then(crate::tui::watchlist_charts::candle_pixel_renderer::CandleKittyPixelRenderer::from_picker);
        *self.rs_kitty_pixel_renderer.borrow_mut() = picker.and_then(make_pixel);
        tracing::info!(
            renderer = if self.kitty_pixel_renderer.borrow().is_some() {
                "kitty_pixel"
            } else {
                "unicode_fallback"
            },
            "INTRADAY_RENDERER_ACTIVE"
        );
    }

    /// Prepare at most one complete chart per renderer outside terminal.draw.
    /// The next normal frame composes the resulting ready protocols.
    pub(crate) fn prepare_pending_chart_artifacts(&mut self) -> bool {
        let mut prepared = false;
        if let Some(renderer) = self.kitty_pixel_renderer.borrow_mut().as_mut() {
            prepared |= renderer.prepare_next();
        }
        if let Some(renderer) = self.rs_kitty_pixel_renderer.borrow_mut().as_mut() {
            prepared |= renderer.prepare_next();
        }
        prepared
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

    #[cfg(any(test, feature = "integration-test-support"))]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn forwarded_live_event_count_for_probe(&self) -> usize {
        self.live_updates
            .as_ref()
            .map(|updates| updates.forwarded_count())
            .unwrap_or(0)
    }

    #[cfg(any(test, feature = "integration-test-support"))]
    pub(crate) fn install_live_updates_from_event_receiver(
        &mut self,
        generation: u64,
        events: tokio::sync::broadcast::Receiver<moo::IpcEvent>,
    ) {
        self.live_updates = Some(crate::tui::ipc::TuiLiveUpdates::from_event_receiver(
            generation, events,
        ));
    }
    pub fn set_visible_group_viewport_width(&self, width: usize) {
        self.visible_group_viewport_width.set(width.max(1));
    }
    #[allow(dead_code)]
    pub(crate) fn active_runtime_identity(&self) -> (u64, u64, u64) {
        (self.app_id, self.live_session_generation, 0)
    }
    pub(super) fn selected_security(&self) -> Option<moo::Security> {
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
#[path = "app_group_policy_tests.rs"]
mod app_group_policy_tests;
#[cfg(test)]
#[path = "app_live_tests.rs"]
mod app_live_tests;

#[cfg(test)]
#[path = "app_load_tests.rs"]
mod app_load_tests;
#[cfg(test)]
#[path = "app_loading_pacing_tests.rs"]
mod app_loading_pacing_tests;
#[cfg(test)]
#[path = "app_status_help_tests.rs"]
mod app_status_help_tests;
#[cfg(test)]
#[path = "r3m004_model_tests.rs"]
mod r3m004_model_tests;

#[cfg(test)]
#[path = "r3m005_render_tests.rs"]
mod r3m005_render_tests;

#[cfg(test)]
#[path = "r3m007_acceptance_tests.rs"]
mod r3m007_acceptance_tests;

#[cfg(test)]
#[path = "sbar001_removal_tests.rs"]
mod sbar001_removal_tests;

#[cfg(test)]
#[path = "r3mcol001_tests.rs"]
mod r3mcol001_tests;

#[cfg(test)]
#[path = "r3mcol002_tests.rs"]
mod r3mcol002_tests;

#[cfg(test)]
#[path = "chdr001_tests.rs"]
mod chdr001_tests;

#[cfg(test)]
#[path = "app_stale_visibility_tests.rs"]
mod app_stale_visibility_tests;

#[cfg(test)]
#[path = "app_chart_picker_tests.rs"]
mod app_chart_picker_tests;

#[cfg(test)]
#[path = "p238_redraw_tests.rs"]
mod p238_redraw_tests;

#[cfg(test)]
#[path = "p239_placement_tests.rs"]
mod p239_placement_tests;

#[cfg(test)]
#[path = "p240_suppression_tests.rs"]
mod p240_suppression_tests;

#[cfg(test)]
#[path = "p241_placement_tests.rs"]
mod p241_placement_tests;

#[cfg(test)]
#[path = "p242_benchmark_target_tests.rs"]
mod p242_benchmark_target_tests;

#[cfg(test)]
#[path = "app_test_fixtures.rs"]
mod app_test_fixtures;
#[cfg(test)]
#[path = "app_transition_tests.rs"]
mod app_transition_tests;

#[cfg(test)]
#[path = "wsb001_tests.rs"]
mod wsb001_tests;

#[cfg(test)]
#[path = "rsttl001_tests.rs"]
mod rsttl001_tests;

#[cfg(test)]
#[path = "chdr003_tests.rs"]
mod chdr003_tests;
