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
use moo::app::opend_lifecycle::OpenDLifecycle;
use moo::app::runtime::rs_trace;
use moo::app::runtime::RSPipelineRuntime;
use ratatui::Terminal;
use std::time::{Duration, Instant};
const LIVE_UPDATE_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// makes `event::poll` return immediately every iteration, so the loop spins
/// at 100%+ CPU (measured 142-198% on a canonical host). The floor bounds the
/// wakeup rate to ~200Hz regardless of the event source; idle iterations still
/// block in `event::poll(LIVE_UPDATE_POLL_INTERVAL)`.
const MAIN_LOOP_MIN_PERIOD: Duration = Duration::from_millis(5);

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DrawReasons(u16);

impl DrawReasons {
    const INITIAL: u16 = 1 << 0;
    const INPUT: u16 = 1 << 1;
    const LIVE_DATA: u16 = 1 << 2;
    const STARTUP: u16 = 1 << 3;
    const MEMBERSHIP: u16 = 1 << 4;
    const GROUP: u16 = 1 << 5;
    const PERIODIC: u16 = 1 << 6;

    pub(crate) fn initial() -> Self {
        Self(Self::INITIAL)
    }
    pub(crate) fn input() -> Self {
        Self(Self::INPUT)
    }
    pub(crate) fn live_data() -> Self {
        Self(Self::LIVE_DATA)
    }
    pub(crate) fn startup() -> Self {
        Self(Self::STARTUP)
    }
    pub(crate) fn membership() -> Self {
        Self(Self::MEMBERSHIP)
    }
    pub(crate) fn group() -> Self {
        Self(Self::GROUP)
    }
    pub(crate) fn periodic() -> Self {
        Self(Self::PERIODIC)
    }

    fn contains(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
    fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
    #[allow(dead_code)]
    fn is_empty(self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DrawSchedulerState {
    dirty: bool,
    pending_reasons: DrawReasons,
}

impl DrawSchedulerState {
    pub(crate) fn new() -> Self {
        Self {
            dirty: true,
            pending_reasons: DrawReasons::initial(),
        }
    }
    pub(crate) fn request(&mut self, reasons: DrawReasons) {
        self.dirty = true;
        self.pending_reasons.insert(reasons);
    }
    pub(crate) fn take(&mut self) -> Option<DrawReasons> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        let reasons = self.pending_reasons;
        self.pending_reasons = DrawReasons::default();
        Some(reasons)
    }
    #[allow(dead_code)]
    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }
}

/// Record a draw request at the scheduler boundary. Keeping this accounting
/// next to the coalescing decision makes trace counters describe actual
/// requests rather than inferred loop iterations.
fn request_draw(
    scheduler: &mut DrawSchedulerState,
    reasons: DrawReasons,
    render_requests: &mut u64,
    dirty_state_transitions: &mut u64,
) {
    *render_requests = render_requests.saturating_add(1);
    if !scheduler.is_dirty() {
        *dirty_state_transitions = dirty_state_transitions.saturating_add(1);
    }
    scheduler.request(reasons);
}
#[path = "app_accessors.rs"]
mod app_accessors;
#[path = "app_actions.rs"]
mod app_actions;
#[path = "app_detail_scroll.rs"]
mod app_detail_scroll;
#[path = "app_etf_market.rs"]
mod app_etf_market;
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
    #[cfg(test)]
    pub(crate) fn recompute_live_rs_for_test(&mut self, symbol: moo::Security) {
        self.last_synced_timeline_symbol = Some(symbol);
        let outcome =
            self.recompute_live_rs_from_timeline(&moo::IpcEvent::Heartbeat { unix_ms: 0 });
        self.latest_live_rs_recompute_outcome = Some(outcome);
    }

    #[cfg(test)]
    pub(crate) fn live_rs_support_snapshot_for_test(
        &self,
        symbol: &moo_domain::Symbol,
    ) -> LiveRsSupportSnapshot {
        let health = self.live_event_diagnostics_snapshot().health;
        let envelope = self.rs_runtime.live_rs(symbol);
        let benchmark = self.rs_runtime.tracked_benchmark(symbol);
        let live_tail_present = self
            .data_store
            .timeline_key_for_symbol(&moo::Security::new(
                moo::Market::Us,
                symbol
                    .as_str()
                    .split_once('.')
                    .map_or(symbol.as_str(), |(_, c)| c),
            ))
            .and_then(|key| self.data_store.timeline_snapshot_by_key(&key))
            .and_then(|_| {
                crate::tui::watchlist_charts::panel::build_rs_intraday_panel_model(self, symbol)
            })
            .and_then(|model| model.live_tail)
            .is_some();
        let reason = if health == crate::tui::live_diagnostics::LiveSessionHealth::Reconnecting {
            LiveRsSupportReason::Reconnecting
        } else if self.latest_live_rs_lifecycle_invalidation.is_some() && envelope.is_none() {
            LiveRsSupportReason::LifecycleInvalidated
        } else if envelope.is_some() && live_tail_present {
            LiveRsSupportReason::LiveCurrent
        } else if envelope.is_some() && !live_tail_present {
            LiveRsSupportReason::StaleProvenanceSuppressed
        } else if self
            .latest_live_rs_recompute_outcome
            .is_some_and(|o| matches!(o, LiveRsRecomputeOutcome::ComputeRejected))
        {
            LiveRsSupportReason::ComputeRejected
        } else if benchmark.is_none() {
            LiveRsSupportReason::BenchmarkNotReady
        } else {
            LiveRsSupportReason::WaitingForLiveInputs
        };
        LiveRsSupportSnapshot {
            health,
            reason,
            symbol: Some(symbol.clone()),
            benchmark,
            live_envelope_present: envelope.is_some(),
            live_tail_present,
            recompute_outcome: None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn reverse_benchmark_dependents_for_test(
        &self,
        benchmark: &moo_domain::Symbol,
    ) -> Vec<moo_domain::Symbol> {
        self.rs_runtime.tracked_symbols_for_benchmark(benchmark)
    }

    pub(crate) fn recompute_live_rs_for_event(
        &mut self,
        event_symbol: moo::Security,
    ) -> Vec<(moo_domain::Symbol, LiveRsRecomputeOutcome)> {
        let Ok(symbol) =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&event_symbol))
        else {
            return Vec::new();
        };
        let mut targets = self.rs_runtime.tracked_symbols_for_benchmark(&symbol);
        if self.rs_runtime.tracked_benchmark(&symbol).is_some() {
            targets.push(symbol);
        }
        targets.sort();
        targets.dedup();
        targets
            .into_iter()
            .filter_map(|target| {
                let (_, code) = target.as_str().split_once('.')?;
                Some((
                    target.clone(),
                    self.recompute_live_rs_outcome(moo::Security::new(moo::Market::Us, code)),
                ))
            })
            .collect()
    }

    #[allow(dead_code)]
    #[allow(dead_code)]
    pub(crate) fn recompute_live_rs_outcome(
        &mut self,
        symbol: moo::Security,
    ) -> LiveRsRecomputeOutcome {
        self.last_synced_timeline_symbol = Some(symbol);
        let outcome =
            self.recompute_live_rs_from_timeline(&moo::IpcEvent::Heartbeat { unix_ms: 0 });
        self.latest_live_rs_recompute_outcome = Some(outcome);
        if outcome == LiveRsRecomputeOutcome::Installed {
            self.latest_live_rs_lifecycle_invalidation = None;
        }
        outcome
    }

    fn recompute_live_rs_from_timeline(
        &mut self,
        _event: &moo::IpcEvent,
    ) -> LiveRsRecomputeOutcome {
        let Some(symbol) = self.last_synced_timeline_symbol.clone() else {
            return LiveRsRecomputeOutcome::TrackedSnapshotMissing;
        };
        let Some(key) = self.data_store.timeline_key_for_symbol(&symbol) else {
            return LiveRsRecomputeOutcome::TrackedSnapshotMissing;
        };
        let Some(tracked) = self.data_store.timeline_snapshot_by_key(&key).cloned() else {
            return LiveRsRecomputeOutcome::TrackedSnapshotMissing;
        };
        let Ok(tracked_symbol) =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&symbol))
        else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let Some(forming) = tracked.forming_bar.as_ref() else {
            self.rs_runtime.clear_live_rs(&tracked_symbol);
            return LiveRsRecomputeOutcome::ComputeRejected;
        };

        let Some(benchmark) = self.rs_runtime.tracked_benchmark(&tracked_symbol) else {
            return LiveRsRecomputeOutcome::BenchmarkUnresolved;
        };
        let Some((_, code)) = benchmark.as_str().split_once('.') else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let benchmark_security = moo::Security::new(moo::Market::Us, code);
        let Some(benchmark_key) = self.data_store.timeline_key_for_symbol(&benchmark_security)
        else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let Some(benchmark_snapshot) = self
            .data_store
            .timeline_snapshot_by_key(&benchmark_key)
            .cloned()
        else {
            return LiveRsRecomputeOutcome::TrackedFormingMissing;
        };
        let Some(benchmark_forming) = benchmark_snapshot.forming_bar.as_ref() else {
            self.rs_runtime.clear_live_rs(&tracked_symbol);
            return LiveRsRecomputeOutcome::BenchmarkFormingMissing;
        };
        if forming.market_session.len() < 10 {
            return LiveRsRecomputeOutcome::ComputeRejected;
        }
        let (Ok(year), Ok(month), Ok(day)) = (
            forming.market_session[0..4].parse(),
            forming.market_session[5..7].parse(),
            forming.market_session[8..10].parse(),
        ) else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let session = moo_domain::SessionId::new(moo_domain::MarketDate::new(year, month, day));
        if forming.market_session != benchmark_forming.market_session {
            return LiveRsRecomputeOutcome::SessionMismatch;
        }
        if forming.minute_identity != benchmark_forming.minute_identity {
            return LiveRsRecomputeOutcome::FormingMinuteMismatch;
        }
        if tracked.completed_bars.is_empty() {
            return LiveRsRecomputeOutcome::TrackedAnchorMissing;
        }
        if benchmark_snapshot.completed_bars.is_empty() {
            return LiveRsRecomputeOutcome::BenchmarkAnchorMissing;
        }
        let tracked_bars: Vec<moo_domain::OneMinuteBar> = tracked
            .completed_bars
            .iter()
            .filter_map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).ok()
            })
            .collect();
        let benchmark_bars: Vec<moo_domain::OneMinuteBar> = benchmark_snapshot
            .completed_bars
            .iter()
            .filter_map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).ok()
            })
            .collect();
        let Ok((minute, sample)) =
            moo::app::runtime::rs_hydration_batch::compute_live_rs_sample_from_canonical(
                session,
                &tracked_bars,
                &benchmark_bars,
                forming,
                benchmark_forming,
            )
        else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let envelope = moo::LiveRsEnvelope {
            symbol: tracked_symbol.clone(),
            benchmark: benchmark.clone(),
            sample,
            tracked_completed_revision: tracked.completed_revision,
            tracked_live_revision: tracked.live_revision,
            benchmark_completed_revision: benchmark_snapshot.completed_revision,
            benchmark_live_revision: benchmark_snapshot.live_revision,
            forming_minute: minute.value().to_string(),
            market_session: forming.market_session.clone(),
            calculation_version: "cumulative_session_v2".into(),
        };
        tracing::info!(target: "p093_acceptance", symbol=%tracked_symbol, benchmark=%benchmark, tracked_live_revision=tracked.live_revision, benchmark_live_revision=benchmark_snapshot.live_revision, forming_minute=%forming.minute_identity, "P093_RS_LIVE_OUTPUT");
        self.rs_runtime.install_live_rs(tracked_symbol, envelope);
        LiveRsRecomputeOutcome::Installed
    }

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
    /// Start or restart the RS pipeline with a new session.
    pub fn rs_start_session(&mut self, session_id: moo_domain::SessionId) {
        self.rs_runtime.start_session(session_id);
    }

    /// Apply an authoritative keyed timeline lifecycle transition before any
    /// later live-RS recomputation. Non-ready lifecycle states invalidate only
    /// derived live envelopes for the affected tracked symbol/dependents; the
    /// completed RS store remains intact.
    pub(crate) fn apply_timeline_lifecycle_transition(
        &mut self,
        key: &moo::TimelineDatasetKey,
        status: crate::tui::data::TimelineStatusInput,
        generation: u64,
        revision: Option<u64>,
    ) -> bool {
        let accepted =
            self.data_store
                .dispatch(crate::tui::data::TuiDataEvent::TimelineKeyStatus {
                    key: key.clone(),
                    status,
                    generation,
                    revision,
                });
        if !accepted {
            return false;
        }
        self.latest_live_rs_lifecycle_invalidation = Some(status);
        let Ok(symbol) =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&key.symbol))
        else {
            return true;
        };
        let mut affected = self.rs_runtime.tracked_symbols_for_benchmark(&symbol);
        if self.rs_runtime.tracked_benchmark(&symbol).is_some() {
            affected.push(symbol);
        }
        affected.sort();
        affected.dedup();
        for tracked in affected {
            self.rs_runtime.clear_live_rs(&tracked);
        }
        true
    }

    /// Feed a SymbolView through the RS pipeline.
    /// Uses the real market timestamp from `view.freshness.last_update_ms`
    /// when available, falling back to the current wall-clock time
    /// truncated to minute alignment.  All events within the same real
    /// minute share the same canonical timestamp, guaranteeing that
    /// tracked and benchmark symbols resolve to identical minute_idx.
    pub fn feed_rs_pipeline(&mut self, view: &moo::SymbolView) {
        if !self.rs_runtime.is_session_active() {
            return;
        }
        let Some(quote) = &view.quote else {
            return;
        };
        let security = moo::api::helpers::format_symbol(&view.symbol);

        // Source the market timestamp: prefer the daemon-provided freshness
        // timestamp, then fall back to the current wall clock truncated to
        // the minute boundary.  Truncation to minute guarantees all symbols
        // in the same clock minute resolve to the same minute_idx.
        let (raw_ms, used_fallback) = match view.freshness.as_ref().and_then(|f| f.last_update_ms) {
            Some(ms) => {
                self.rs_runtime.health.ts_events_with_market_time += 1;
                self.rs_runtime.health.ts_last_market_source = "freshness.last_update_ms".into();
                self.rs_runtime.health.ts_last_market_ms = ms;
                (ms, false)
            }
            None => {
                let fallback = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64;
                self.rs_runtime.health.ts_events_with_fallback_time += 1;
                self.rs_runtime.health.ts_last_fallback_ms = fallback;
                (fallback, true)
            }
        };
        // Truncate to minute boundary so all events in same clock minute
        // share the same canonical timestamp.
        let timestamp_ms = ((raw_ms / 60_000) * 60_000) as u64;
        // Track distinct minutes observed
        if used_fallback {
            // When using fallback, track minute changes relative to first event
            static FIRST_FALLBACK_MINUTE: std::sync::atomic::AtomicI64 =
                std::sync::atomic::AtomicI64::new(-1);
            let this_min = raw_ms / 60_000;
            let prev = FIRST_FALLBACK_MINUTE.swap(this_min, std::sync::atomic::Ordering::Relaxed);
            if prev >= 0 && prev != this_min {
                self.rs_runtime.health.ts_distinct_minutes += 1;
            }
        }

        let event = moo::normalizer::NormalizedMarketEvent {
            security,
            sub_type: "BasicQuote".to_string(),
            timestamp_ms,
            payload: moo::normalizer::NormalizedPayload::QuoteData {
                last_price: quote.last_price.clone(),
                volume: quote.volume,
                change_rate: quote.change_rate.clone(),
            },
        };
        self.rs_runtime.process_normalized_event(&event);
    }

    /// Apply fetched current-session K_1M history to the RS pipeline
    /// (BUGFIX-B05/B08).  The ENTIRE historical RS compute (candle
    /// conversion, benchmark preparation, minute alignment, full-series
    /// calculation) runs on the background startup worker and arrives as one
    /// immutable `MultiSymbolRsBatch`.  The main thread only validates the
    /// generation, re-anchors the live session if the market-data date
    /// differs (000P.4), atomically installs the batch (one store
    /// transaction, one public revision), marks the view dirty once, and
    /// requests exactly one draw.
    fn apply_rs_batch(
        &mut self,
        batch: moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch,
    ) -> bool {
        tracing::info!(target: "rs_switch_trace", stage = "RS_BATCH_GATE_CHECK", benchmark = %batch.benchmark, batch_rs_hydration_generation = batch.startup_generation, current_rs_hydration_generation = self.rs_hydration_generation, batch_policy_generation = batch.benchmark_policy_generation, current_policy_generation = self.rs_policy_generation, symbol_count = batch.results.len(), sample_count = batch.results.iter().map(|r| r.samples.len()).sum::<usize>(), "RS batch gate check");
        // Stale startup generations are rejected atomically.
        let gate_ok = batch.startup_generation == self.rs_hydration_generation
            && batch.context_matches(&self.rs_policy, self.rs_policy_generation);
        tracing::info!(target = "rs_switch_trace", stage = "RS_BATCH_GATE", accepted = gate_ok, incoming_generation = batch.startup_generation, current_generation = self.rs_hydration_generation, incoming_symbols = batch.results.len(), current_rows = self.current_model().map(|m| m.rows.len()).unwrap_or(0), benchmark = %batch.benchmark, "RS_BATCH_GATE");
        if !gate_ok {
            let reason = if batch.startup_generation != self.rs_hydration_generation {
                "rs_hydration_generation"
            } else if batch.benchmark_policy_generation != self.rs_policy_generation {
                "policy_generation"
            } else if batch.benchmark != self.rs_policy.default.symbol().clone() {
                "benchmark_mismatch"
            } else {
                "sample_benchmark_mismatch"
            };
            tracing::warn!(
                target: "rs_benchmark_transaction",
                event = "stale_batch_rejected",
                rejection_reason = reason,
                batch_generation = batch.startup_generation,
                current_generation = self.rs_hydration_generation,
                policy_generation = self.rs_policy_generation,
                batch_policy_generation = batch.benchmark_policy_generation,
                batch_benchmark = %batch.benchmark,
                current_benchmark = %self.rs_policy.default.as_str(),
                "stale or mismatched RS hydration batch rejected"
            );
            return false;
        }
        if batch.results.is_empty() {
            return false;
        }
        if !self.rs_runtime.is_session_active() {
            return false;
        }
        // 000P.4 re-anchor: if the batch was computed for a different market
        // date than the live session, start a new session (resets the store)
        // before installing.
        let current_session = self.rs_runtime.session_id();
        let needs_reanchor = current_session != Some(batch.session_id);
        if needs_reanchor {
            rs_trace::trace(
                "hydration_session_reanchored",
                &[
                    ("from", format!("{current_session:?}")),
                    ("to", format!("{:?}", batch.session_id)),
                ],
            );
            self.rs_runtime.start_session(batch.session_id);
        }
        // One atomic install: ingest bars, one store transaction, one public
        // revision, computed minutes marked for the live path.
        let before_samples = self.rs_runtime.health.store_total_samples.get();
        let rs_apply = crate::tui::startup_trace::milestone_begin("RS_BATCH_APPLY_BEGIN");
        tracing::info!(target = "rs_switch_trace", stage = "RS_BATCH_APPLY_BEGIN", generation = batch.startup_generation, benchmark = %batch.benchmark, symbols = batch.results.len(), "RS_BATCH_APPLY_BEGIN");
        let changed = self.rs_runtime.install_rs_batch(&batch);
        if crate::tui::startup::p072_acceptance_trace_enabled() {
            for result in &batch.results {
                let tracked_symbol = result.symbol.clone();
                if let Some(provenance) = self.rs_runtime.rs_provenance(&tracked_symbol) {
                    tracing::info!(target: "p072_acceptance", "P072_RS_PROVENANCE symbol={} trust={:?} tracked_key={:?} tracked_revision={} benchmark={} benchmark_key={:?} benchmark_revision={} market_session={:?} last_completed_minute={:?} calculation_version={}", tracked_symbol, provenance.trust, provenance.tracked_series_key, provenance.tracked_revision.completed_revision, result.benchmark, provenance.benchmark_series_key, provenance.benchmark_revision.completed_revision, provenance.market_session, provenance.last_completed_minute, provenance.calculation_version);
                }
            }
            crate::tui::startup::p072_emit_private_fetch_counts();
            crate::tui::startup::p072_emit_canonical_acquisition_counts();
        }
        rs_apply.end();
        crate::tui::startup_trace::milestone("RS_BATCH_APPLY_END");
        tracing::info!(
            target: "rs_benchmark_transaction",
            event = "batch_activated",
            benchmark = %batch.benchmark,
            policy_generation = self.rs_policy_generation,
            stage = "RS_BATCH_INSTALL",
            symbols = batch.results.len(),
            samples_installed = changed,
            points_computed = self.rs_runtime.health.rs_batch_points_computed,
            commits = self.rs_runtime.health.rs_batch_commits,
            revision_bumps = self.rs_runtime.health.rs_batch_revision_bumps,
            formula_version = "cumulative_session_v2",
            "TIMELINE_REFRESH_TRACE"
        );
        tracing::info!(target: "rs_switch_trace", stage = "RS_STORE_AFTER_APPLY", benchmark = %batch.benchmark, rs_hydration_generation = batch.startup_generation, policy_generation = batch.benchmark_policy_generation, before_samples, after_samples = self.rs_runtime.health.store_total_samples.get(), revision = self.rs_runtime.health.rs_batch_revision_bumps, "RS store state after apply");
        self.rs_numeric_probe(&batch);
        for result in &batch.results {
            tracing::info!(target: "rs_switch_trace", stage = "RS_SNAPSHOT_BUILT", benchmark = %batch.benchmark, symbol = %result.symbol, rs_hydration_generation = batch.startup_generation, policy_generation = batch.benchmark_policy_generation, sample_count = result.samples.len(), "RS snapshot built");
        }

        if changed == 0 {
            return false;
        }
        self.rs_chain_probe("hydration_completed");
        crate::tui::startup_trace::emit(
            "background_hydration_complete",
            Some(self.live_session_generation),
            None,
            None,
        );
        // Exactly one dirty transition for the whole batch -> one draw.
        true
    }

    /// Emit a bounded numeric proof for the active cumulative formula. This
    /// is opt-in with MOO_RS_TRACE=1 and samples only the anchor plus the next
    /// two aligned points per hydrated symbol.
    fn rs_numeric_probe(&self, batch: &moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch) {
        if !rs_trace::enabled() {
            return;
        }
        for result in &batch.results {
            let Some((anchor_minute, anchor_sample)) = result.samples.first() else {
                continue;
            };
            let Some(anchor_tracked) = result
                .tracked_bars
                .iter()
                .find(|bar| bar.minute_ts == anchor_sample.minute_ts)
            else {
                continue;
            };
            let Some(anchor_benchmark) = result
                .benchmark_bars
                .iter()
                .find(|bar| bar.minute_ts == anchor_sample.minute_ts)
            else {
                continue;
            };
            for (minute, sample) in result.samples.iter().take(3) {
                let (Some(tracked), Some(benchmark)) = (
                    result
                        .tracked_bars
                        .iter()
                        .find(|bar| bar.minute_ts == sample.minute_ts),
                    result
                        .benchmark_bars
                        .iter()
                        .find(|bar| bar.minute_ts == sample.minute_ts),
                ) else {
                    continue;
                };
                let Some(stored_rs) = sample.value.map(|value| value.as_decimal()) else {
                    continue;
                };
                let expected_rs = (tracked.close / anchor_tracked.close)
                    / (benchmark.close / anchor_benchmark.close);
                let display_percent = (stored_rs - 1.0) * 100.0;
                rs_trace::trace(
                    "rs_cumulative_numeric_sample",
                    &[
                        ("formula_version", "cumulative_session_v2".to_string()),
                        ("symbol", result.symbol.as_str().to_string()),
                        ("benchmark", batch.benchmark.as_str().to_string()),
                        ("anchor_minute", anchor_minute.value().to_string()),
                        ("minute", minute.value().to_string()),
                        ("stock_anchor_close", anchor_tracked.close.to_string()),
                        ("benchmark_anchor_close", anchor_benchmark.close.to_string()),
                        ("stock_close", tracked.close.to_string()),
                        ("benchmark_close", benchmark.close.to_string()),
                        ("stored_rs", stored_rs.to_string()),
                        ("expected_rs", expected_rs.to_string()),
                        ("display_percent", display_percent.to_string()),
                    ],
                );
            }
        }
    }

    /// Emit a consolidated RS1m chain-probe record (MOO_RS_TRACE=1) covering
    /// every stage from hydration through the current snapshot, so a single
    /// live run identifies the first broken stage. Read-only diagnostics.
    fn rs_chain_probe(&self, reason: &'static str) {
        if !moo::app::runtime::rs_trace::enabled() {
            return;
        }
        let probe_snapshot = self
            .current_model()
            .and_then(|model| model.rows.first().map(|row| row.security.clone()))
            .and_then(|security| {
                moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&security))
                    .ok()
            })
            .and_then(|sym| self.rs_runtime.snapshot(&sym));
        let snapshot_exists = probe_snapshot.is_some().to_string();
        let snapshot_valid = probe_snapshot
            .as_ref()
            .map(|snap| snap.valid_count.to_string())
            .unwrap_or_else(|| "none".into());
        let snapshot_minutes = probe_snapshot
            .as_ref()
            .and_then(|snap| snap.completed_minute)
            .map(|m| m.value().to_string())
            .unwrap_or_else(|| "none".into());
        let snapshot_revision = probe_snapshot
            .as_ref()
            .map(|snap| snap.revision.to_string())
            .unwrap_or_else(|| "0".into());
        let h = &self.rs_runtime.health;
        moo::app::runtime::rs_trace::trace(
            "rs_chain_probe",
            &[
                ("reason", reason.to_string()),
                ("session_date", h.session_date.clone()),
                ("tracked_events_total", h.tracked_events_total.to_string()),
                (
                    "benchmark_events_total",
                    h.benchmark_events_total.to_string(),
                ),
                (
                    "reconstructed_minutes_total",
                    h.reconstructed_minutes_total.to_string(),
                ),
                ("samples_valid_total", h.samples_valid_total.to_string()),
                ("store_revision", snapshot_revision.clone()),
                ("snapshot_exists", snapshot_exists),
                ("snapshot_valid_count", snapshot_valid),
                ("snapshot_completed_minute", snapshot_minutes),
                ("snapshot_revision", snapshot_revision),
                (
                    "renderer_invocations_total",
                    h.renderer_invocations_total.get().to_string(),
                ),
            ],
        );
    }

    /// Initialize the RS pipeline with current watchlist symbols.
    /// Must be called after the membership/watchlist is loaded.
    /// The session date is derived by the SessionResolver from the current
    /// UTC time — App no longer computes dates directly.
    pub fn init_rs_pipeline(&mut self) {
        // 000P.6: a membership change swaps the symbol set — drop stale render
        // cache entries so the cache stays bounded by the current symbols.
        self.rs_render_cache.borrow_mut().clear();
        // Start a session if not already active
        if !self.rs_runtime.is_session_active() {
            // Use SessionResolver to determine the session date from now.
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            let ts = moo_domain::UtcMillis::from_unix_millis(now_ms as i64);
            let resolver = moo::app::runtime::session::SessionResolver::for_timestamp(ts);
            self.rs_runtime.start_session(resolver.session_id());
        }

        // Resolve one immutable benchmark policy for both live registration
        // and the background historical worker.
        let securities: Vec<moo::Security> = self
            .current_model()
            .map(|model| model.rows.iter().map(|row| row.security.clone()).collect())
            .unwrap_or_default();

        for security in securities {
            let subject = match moo_domain::Symbol::parse_qualified(
                moo::api::helpers::format_symbol(&security),
            ) {
                Ok(subject) => subject,
                Err(_) => continue,
            };
            let benchmark_id = self.rs_policy.resolve_benchmark_for(&subject);
            let benchmark = benchmark_id.symbol().clone();
            let benchmark_security = benchmark_id.security();
            if !self.rs_benchmark_symbols.contains(&benchmark_security) {
                self.rs_benchmark_symbols.push(benchmark_security);
            }
            let tracked = match moo::api::helpers::canonical_symbol(&security) {
                Ok(tracked) => tracked,
                Err(err) => {
                    tracing::warn!(security = ?security, ?err, "RS1m: security is not canonical");
                    continue;
                }
            };
            if let Err(err) = self
                .rs_runtime
                .add_tracked_symbol(tracked, benchmark.clone())
            {
                tracing::warn!(?err, "RS1m: tracked symbol rejected at canonical boundary");
            }
        }

        // Explicit benchmark subscription verification: required benchmarks must be
        // in the daemon feed set (core_symbols are always subscribed).
        let required = self.rs_runtime.required_benchmark_symbols();
        let missing =
            moo::api::helpers::missing_benchmark_securities(&required, &self.core_symbols);
        self.rs_benchmark_missing = missing.iter().map(|s| s.as_str().to_string()).collect();
        if !self.rs_benchmark_missing.is_empty() {
            tracing::warn!(missing = ?self.rs_benchmark_missing, "RS1m: benchmark symbols not subscribed");
        }
        // BUGFIX-B05: historical K_1M hydration is fetched by the background
        // startup worker and applied via apply_rs_hydration when it arrives;
        // it must not block the first render with synchronous IPC.
    }

    /// Stop the RS pipeline and clear all session data.
    pub fn rs_reset(&mut self) {
        self.rs_runtime.reset();
        self.rs_benchmark_missing.clear();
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

    fn drain_startup_events(&mut self) -> bool {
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
    pub(super) fn main_poll_timeout_at(&self, _now: Instant) -> Duration {
        LIVE_UPDATE_POLL_INTERVAL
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
mod draw_scheduler_tests {
    use super::{DrawReasons, DrawSchedulerState};

    #[test]
    fn initial_state_requests_one_draw() {
        let mut state = DrawSchedulerState::new();
        assert!(state.take().is_some());
        assert!(state.take().is_none());
    }

    #[test]
    fn idle_iteration_does_not_draw() {
        let mut state = DrawSchedulerState::new();
        let _ = state.take();
        assert!(state.take().is_none());
    }

    #[test]
    fn multiple_updates_coalesce_to_one_draw() {
        let mut state = DrawSchedulerState::new();
        let _ = state.take();
        state.request(DrawReasons::live_data());
        state.request(DrawReasons::input());
        let reasons = state.take().expect("coalesced draw");
        assert!(reasons.contains(DrawReasons::live_data()));
        assert!(reasons.contains(DrawReasons::input()));
        assert!(state.take().is_none());
    }

    #[test]
    fn resize_like_request_marks_dirty() {
        let mut state = DrawSchedulerState::new();
        let _ = state.take();
        state.request(DrawReasons::periodic());
        assert!(state.take().is_some());
    }
}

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
