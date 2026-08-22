use crate::tui::app::{App, ScreenState};
use crate::tui::data_integrity::DataIntegrity;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::live_diagnostics::LiveEventDiagnostics;
use crate::tui::market_breadth::MarketBreadthWorkflow;
use crate::tui::membership_refresh::MembershipRefreshWorker;
use crate::tui::model::{DetailScroll, MainPanelFocus, TuiPage, WatchlistContext};
use crate::tui::price_flash::PriceFlashState;
use crate::tui::status_arbitration::{StatusArbitrator, UiStatusDurations};
use crate::tui::us_industry_monitor::IndustryMonitorWorkflow;
use crate::tui::watchlist_membership::{WatchlistMembershipState, DEFAULT_MEMBERSHIP_TTL};
use crate::tui::watchlist_mutation::RequestIdAllocator;
use moo::app::opend_lifecycle::OpenDLifecycle;
use moo::app::runtime::RSPipelineRuntime;

impl App {
    pub fn new(client: TuiIpcClient) -> Self {
        Self::with_benchmark_timeout_and_policy(
            client,
            std::time::Duration::from_millis(10_000),
            moo_domain::RsBenchmarkPolicy::default(),
        )
    }
    pub fn with_benchmark_timeout(
        client: TuiIpcClient,
        request_timeout: std::time::Duration,
    ) -> Self {
        Self::with_benchmark_timeout_and_policy(
            client,
            request_timeout,
            moo_domain::RsBenchmarkPolicy::default(),
        )
    }
    pub fn with_benchmark_timeout_and_policy(
        client: TuiIpcClient,
        request_timeout: std::time::Duration,
        rs_policy: moo_domain::RsBenchmarkPolicy,
    ) -> Self {
        let (wl_tx, wl_rx) = ::std::sync::mpsc::channel();
        let wl_cmd_tx =
            crate::tui::watchlist_mutation::start_mutation_worker(wl_tx, request_timeout);
        let (reorder_cmd_tx, reorder_rx) = crate::tui::reorder_worker::start_worker();
        let (stock_detail_tx, stock_detail_rx) = ::std::sync::mpsc::channel();
        let app_id = 0;
        Self {
            client,
            request_timeout,
            show_status: false,
            show_detail: false,
            show_help: false,
            app_id,
            detail_scroll: DetailScroll::default(),
            detail_visible_body_rows: std::cell::Cell::new(0),
            industry_constituent_visible_rows: std::cell::Cell::new(0),
            watchlist_context: WatchlistContext::default(),
            visible_watchlist_focus: crate::tui::model::VisibleWatchlistFocus::default(),
            visible_group_index: 0,
            visible_group_scroll_offset: 0,
            visible_group_viewport_width: std::cell::Cell::new(1),
            current_group: None,
            group_picker: None,
            benchmark_picker: None,
            chart_symbol_picker: None,
            rs_policy_generation: 1,
            state: ScreenState::Loading,
            process_started_at: std::time::Instant::now(),
            first_frame_recorded: false,
            startup_generation: 0,
            rs_hydration_generation: 0,
            startup_worker_is_rs_only: false,
            startup_worker: None,
            initial_load_started: false,
            startup_retry_attempt: 0,
            startup_retry_at: None,
            manual_add_input: None,
            manual_add_restore_focus: None,
            live_updates: None,
            last_synced_timeline_symbol: None,
            last_symbol_quotes: std::collections::HashMap::new(),
            data_store: crate::tui::data::TuiStore::default(),
            candle_universe: moo_domain::CandleChartUniverse::new(Vec::new()),
            kitty_pixel_renderer: std::cell::RefCell::new(None),
            candle_pixel_renderer: std::cell::RefCell::new(None),
            rs_kitty_pixel_renderer: std::cell::RefCell::new(None),
            rs_render_cache: std::cell::RefCell::new(
                crate::tui::watchlist_charts::rs_render_cache::RsRenderCache::new(),
            ),
            timeline_widget_cache: std::cell::RefCell::new(
                crate::tui::presentation::timeline::TimelineWidgetCache::new(),
            ),
            active_custom_group_members: std::collections::HashSet::new(),
            live_event_diagnostics: LiveEventDiagnostics::default(),
            latest_live_rs_recompute_outcome: None,
            latest_live_rs_lifecycle_invalidation: None,
            data_integrity: DataIntegrity::default(),
            price_flash: PriceFlashState::default(),
            main_panel_focus: MainPanelFocus::Watchlist,
            core_symbols: Vec::new(),
            core_quotes: std::collections::HashMap::new(),
            wl_pending: None,
            wl_cmd_tx,
            wl_rx,
            wl_allocator: RequestIdAllocator::new(2001),
            reorder_pending: None,
            reorder_cmd_tx,
            reorder_rx,
            status_arb: StatusArbitrator::new(UiStatusDurations::default()),
            membership: WatchlistMembershipState::Unconfigured,
            membership_pending: None,
            membership_refresh_queued: false,
            membership_worker: MembershipRefreshWorker::start(request_timeout),
            group_activation_generation: 0,
            group_activation_pending: None,
            group_activation_error: None,
            group_activation_inflight: std::collections::HashMap::new(),
            group_activation_worker: crate::tui::group_activation::GroupActivationWorker::start(
                request_timeout,
            ),
            membership_generation: 0,
            membership_ttl: DEFAULT_MEMBERSHIP_TTL,
            group_refresh_generation: 0,
            group_refresh_in_flight: false,
            group_refresh_last_attempt: None,
            daemon_status: None,
            live_session_generation: 0,
            last_live_ingest_timestamp_ms: None,
            last_history_ingest_timestamp_ms: None,
            market_breadth: MarketBreadthWorkflow::default(),
            us_industry_monitor: IndustryMonitorWorkflow::default(),
            etf_market: crate::tui::etf_market::EtfMarketState::default(),
            rs_benchmark_symbols: Vec::new(),
            rs_benchmark_missing: Vec::new(),
            rs_policy: rs_policy.clone(),
            rs_policy_persisted: false,
            rs_policy_inconsistent: false,
            #[cfg(test)]
            rs_static_counters: Default::default(),
            #[cfg(test)]
            rs_inject_persistence_failure: false,
            #[cfg(test)]
            rs_inject_rollback_failure: false,
            #[cfg(test)]
            rs_inject_commit_failure: false,
            selected_industry_code: None,
            rs_runtime: RSPipelineRuntime::with_policy(rs_policy),
            chart_view: crate::tui::chart_view::ChartViewState::default(),
            opend: OpenDLifecycle::new(),
            page: TuiPage::Dashboard,
            stock_detail: None,
            stock_detail_generation: 0,
            stock_detail_tx,
            stock_detail_rx,
        }
    }
}
