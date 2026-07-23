use crate::tui::app::{App, ScreenState};
use crate::tui::data_integrity::DataIntegrity;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::live_diagnostics::LiveEventDiagnostics;
use crate::tui::market_breadth::MarketBreadthWorkflow;
use crate::tui::membership_refresh::MembershipRefreshWorker;
use crate::tui::model::{DetailScroll, MainPanelFocus, TuiPage, WatchlistContext};
use crate::tui::period_rank::PeriodRankWorkflow;
use crate::tui::price_flash::PriceFlashState;
use crate::tui::relative_strength::{RelativeStrengthFeatureState, RsRequestPlanningStatus};
use crate::tui::status_arbitration::{StatusArbitrator, UiStatusDurations};
use crate::tui::us_industry_monitor::IndustryMonitorWorkflow;
use crate::tui::watchlist_membership::{WatchlistMembershipState, DEFAULT_MEMBERSHIP_TTL};
use crate::tui::watchlist_mutation::RequestIdAllocator;

impl App {
    pub fn new(client: TuiIpcClient) -> Self {
        Self::with_rs_benchmark(
            client,
            crate::tui::relative_strength::RelativeStrengthConfig::default().benchmark,
        )
    }
    pub fn with_rs_benchmark(client: TuiIpcClient, benchmark: crate::Security) -> Self {
        Self::with_benchmark_timeout(client, benchmark, std::time::Duration::from_millis(10_000))
    }
    pub fn with_benchmark_timeout(
        client: TuiIpcClient,
        benchmark: crate::Security,
        request_timeout: std::time::Duration,
    ) -> Self {
        let (wl_tx, wl_rx) = ::std::sync::mpsc::channel();
        let wl_cmd_tx =
            crate::tui::watchlist_mutation::start_mutation_worker(wl_tx, request_timeout);
        let (reorder_cmd_tx, reorder_rx) = crate::tui::reorder_worker::start_worker();

        let (stock_detail_tx, stock_detail_rx) = ::std::sync::mpsc::channel();
        let app_id = crate::tui::diagnostics::object_id(&client);
        Self {
            client,
            show_status: false,
            show_detail: false,
            show_help: false,
            show_rs_inspector: false,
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
            state: ScreenState::Loading,
            process_started_at: std::time::Instant::now(),
            first_frame_recorded: false,
            startup_generation: 0,
            startup_worker: None,
            startup_retry_attempt: 0,
            startup_retry_at: None,
            benchmark_diag: crate::tui::benchmark_diagnostics::BenchmarkDiagSink::new(),
            manual_add_input: None,
            manual_add_restore_focus: None,
            live_updates: None,
            live_event_diagnostics: LiveEventDiagnostics::default(),
            data_integrity: DataIntegrity::default(),
            price_flash: PriceFlashState::default(),
            period_rank: PeriodRankWorkflow::default(),
            period_rank_next_refresh_at: None,
            period_rank_selection: None,
            period_rank_selection_index: None,
            period_rank_refresh_in_flight: false,
            main_panel_focus: MainPanelFocus::Watchlist,
            core_symbols: Vec::new(),
            core_quotes: std::collections::HashMap::new(),
            relative_strength: RelativeStrengthFeatureState::new(benchmark),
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
            group_refresh_generation: 0,
            group_refresh_in_flight: false,
            group_refresh_last_attempt: None,
            benchmark_validation_generation: 0,
            benchmark_validation_in_flight: false,
            rs_plan_status: RsRequestPlanningStatus::WaitingForValidatedConfig,
            rs_active_plan: None,
            rs_subject_universe_generation: 0,
            did_emit_request_planned_qqq: false,
            last_ipc_plan_generation: 0,
            rs_plan_generation: 1,
            benchmark_assignment_generation: 0,
            rs_plan_in_flight: false,
            rs_plan_last_identity: None,
            last_ensure_rs_payload_hash: None,
            group_activation_worker: crate::tui::group_activation::GroupActivationWorker::start(
                request_timeout,
            ),
            membership_generation: 0,
            membership_ttl: DEFAULT_MEMBERSHIP_TTL,
            daemon_status: None,
            live_session_generation: 0,
            last_live_ingest_timestamp_ms: None,
            last_history_ingest_timestamp_ms: None,
            market_breadth: MarketBreadthWorkflow::default(),
            etf_market: crate::tui::etf_market::EtfMarketState::default(),
            benchmark_config: None,
            benchmark_series_cache: crate::tui::relative_strength::BenchmarkSeriesCache::default(),
            benchmark_validation_status:
                crate::tui::relative_strength::benchmark::BenchmarkValidationStatus::Valid {
                    snapshot: crate::tui::relative_strength::benchmark::ValidatedBenchmarkConfig {
                        default_benchmark: crate::Security::new(crate::Market::Us, "QQQ"),
                        overrides: std::collections::BTreeMap::new(),
                        config_generation: 0,
                        membership_version: 0,
                        validation_generation: 0,
                        validated_at: std::time::Instant::now(),
                    },
                },
            us_industry_monitor: IndustryMonitorWorkflow::default(),
            selected_industry_code: None,
            page: TuiPage::Dashboard,

            stock_detail: None,
            stock_detail_generation: 0,
            stock_detail_tx,
            stock_detail_rx,
        }
    }
}
