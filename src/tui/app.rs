use std::io;

use crossterm::event::{self, Event};
use ratatui::{backend::Backend, Terminal};

use super::{
    input::{map_key_event, Action},
    ipc::TuiIpcClient,
    model::{build_loaded_model, LoadedViewModel, SelectedSymbolDetail},
    render,
};

#[derive(Debug, Clone, PartialEq, Eq)]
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
    selected: usize,
    current_group: Option<String>,
    group_input: Option<String>,
    state: ScreenState,
}

impl App {
    pub fn new(client: TuiIpcClient) -> Self {
        Self {
            client,
            show_status: true,
            selected: 0,
            current_group: None,
            group_input: None,
            state: ScreenState::Loading,
        }
    }

    pub fn load_initial(&mut self) {
        self.reload();
    }

    pub fn run<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> io::Result<()> {
        self.load_initial();
        loop {
            terminal.draw(|frame| render::draw(frame, self))?;
            if let Event::Key(key) = event::read()? {
                if let Some(action) = map_key_event(key, self.group_input_active()) {
                    if self.apply(action) {
                        return Ok(());
                    }
                }
            }
        }
    }

    pub fn apply(&mut self, action: Action) -> bool {
        match action {
            Action::Quit => true,
            Action::Reload => {
                self.reload();
                false
            }
            Action::ToggleStatus => {
                self.show_status = !self.show_status;
                false
            }
            Action::MoveUp => {
                if self.selected > 0 {
                    self.selected -= 1;
                }
                false
            }
            Action::MoveDown => {
                let row_count = self.rows_len();
                if self.selected + 1 < row_count {
                    self.selected += 1;
                }
                false
            }
            Action::BeginGroupInput => {
                self.group_input = Some(self.current_group.clone().unwrap_or_default());
                false
            }
            Action::GroupInputChar(ch) => {
                if let Some(buffer) = &mut self.group_input {
                    buffer.push(ch);
                }
                false
            }
            Action::GroupInputBackspace => {
                if let Some(buffer) = &mut self.group_input {
                    buffer.pop();
                }
                false
            }
            Action::GroupInputApply => {
                if let Some(buffer) = self.group_input.take() {
                    let next_group = normalized_group_input(&buffer);
                    self.reload_for_group(next_group);
                }
                false
            }
            Action::GroupInputCancel => {
                self.group_input = None;
                false
            }
        }
    }

    pub fn reload(&mut self) {
        self.reload_for_group(self.current_group.clone());
    }

    pub fn reload_for_group(&mut self, requested_group: Option<String>) {
        let result = self.client.load_watchlist(requested_group.clone());
        self.apply_load_result(result, requested_group);
    }

    pub fn apply_load_result(
        &mut self,
        result: Result<super::ipc::TuiLoadResult, String>,
        requested_group: Option<String>,
    ) {
        let previous_loaded = self.current_model().cloned();
        self.state = ScreenState::Loading;
        match result {
            Ok(load) => {
                let model = build_loaded_model("Connected", &load.status, &load.watchlist);
                if model.rows.is_empty() {
                    self.selected = 0;
                } else {
                    self.selected = self.selected.min(model.rows.len().saturating_sub(1));
                }
                self.current_group = requested_group;
                self.state = ScreenState::Loaded {
                    model,
                    last_error: None,
                };
            }
            Err(message) => {
                if let Some(model) = previous_loaded {
                    if model.rows.is_empty() {
                        self.selected = 0;
                    } else {
                        self.selected = self.selected.min(model.rows.len().saturating_sub(1));
                    }
                    self.state = ScreenState::Loaded {
                        model,
                        last_error: Some(message),
                    };
                } else {
                    self.selected = 0;
                    self.state = ScreenState::Error { message };
                }
            }
        }
    }

    pub fn show_status(&self) -> bool {
        self.show_status
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn state(&self) -> &ScreenState {
        &self.state
    }

    pub fn current_model(&self) -> Option<&LoadedViewModel> {
        match &self.state {
            ScreenState::Loaded { model, .. } => Some(model),
            ScreenState::Loading | ScreenState::Error { .. } => None,
        }
    }

    pub fn current_detail(&self) -> Option<&SelectedSymbolDetail> {
        self.current_model()
            .and_then(|model| model.selected_detail(self.selected))
    }

    pub fn last_error(&self) -> Option<&str> {
        match &self.state {
            ScreenState::Loaded { last_error, .. } => last_error.as_deref(),
            ScreenState::Loading => None,
            ScreenState::Error { message } => Some(message.as_str()),
        }
    }

    pub fn socket_path(&self) -> &str {
        self.client.socket_path()
    }

    pub fn current_group(&self) -> Option<&str> {
        self.current_group.as_deref()
    }

    pub fn current_group_label(&self) -> &str {
        self.current_group.as_deref().unwrap_or("All")
    }

    pub fn group_input_active(&self) -> bool {
        self.group_input.is_some()
    }

    pub fn group_input_value(&self) -> Option<&str> {
        self.group_input.as_deref()
    }

    fn rows_len(&self) -> usize {
        match &self.state {
            ScreenState::Loaded { model, .. } => model.rows.len(),
            ScreenState::Loading | ScreenState::Error { .. } => 0,
        }
    }
}

fn normalized_group_input(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        daemon::{
            BasicQuotePolicyStats, DaemonDiagnosticsStatus, DaemonStats, KlinePolicyStats,
            OrderBookPolicyStats, TickerPolicyStats, TimelinePolicyStats,
        },
        BasicQuote, CandlesView, DaemonStatus, FeedDataStatus, GetSnapshotSource, Market,
        MarketDataQuoteDisplay, MarketDataView, MarketDataViewEntry, MarketDataViewError,
        MarketDataViewErrorScope, RefreshStatus, Security, StartupFeedAcquisitionResult,
        StartupFeedStatus, WatchlistMarketDataView, WatchlistMarketDataViewDiagnostics,
        WatchlistMarketDataViewSource,
    };

    fn sample_status(subscription_count: usize, subscriber_count: usize) -> DaemonStatus {
        DaemonStatus {
            stats: DaemonStats::default(),
            subscriber_count,
            subscription_count,
            pending_unsubscribe_count: 0,
            basic_quote_policy: BasicQuotePolicyStats::default(),
            order_book_policy: OrderBookPolicyStats::default(),
            ticker_policy: TickerPolicyStats::default(),
            kline_policy: KlinePolicyStats::default(),
            timeline_policy: TimelinePolicyStats::default(),
            startup_feed: StartupFeedStatus::Success(StartupFeedAcquisitionResult {
                total_candidates: 2,
                watchlist_candidates: 2,
                restored_candidates: 0,
                open: 2,
                closed: 0,
                unknown: 0,
                fallback: 0,
                subscribed: 2,
                skipped: 0,
                decisions: Vec::new(),
            }),
            diagnostics: DaemonDiagnosticsStatus {
                startup_feed_force_fail: false,
            },
            last_refresh: RefreshStatus::NotRun,
        }
    }

    fn sample_watchlist(
        symbols: &[&str],
        group_name: Option<&str>,
        group_found: bool,
    ) -> WatchlistMarketDataView {
        let results = symbols
            .iter()
            .map(|code| {
                let security = Security::new(Market::Us, *code);
                MarketDataViewEntry {
                    security: security.clone(),
                    snapshot: Some(BasicQuote {
                        security: security.clone(),
                        name: Some((*code).to_string()),
                        is_suspended: false,
                        cur_price: 100.0,
                        last_close_price: 99.0,
                        open_price: 99.5,
                        high_price: 100.5,
                        low_price: 98.5,
                        volume: 10,
                        turnover: 1000.0,
                        turnover_rate: 0.1,
                        amplitude: 0.2,
                        update_time: Some("2026-06-27 12:00:00".to_string()),
                        update_timestamp: Some(1.0),
                    }),
                    snapshot_source: Some(GetSnapshotSource::OpenD),
                    quote_display: Some(MarketDataQuoteDisplay {
                        last: Some("100.000000".to_string()),
                        change: Some("1.000000".to_string()),
                        change_rate: Some("1.010101".to_string()),
                    }),
                    candles: vec![
                        CandlesView {
                            symbol: security.clone(),
                            period: crate::KlinePeriod::Min3,
                            items: Vec::new(),
                            freshness: None,
                            status: FeedDataStatus::SubscribedNoData,
                        },
                        CandlesView {
                            symbol: security.clone(),
                            period: crate::KlinePeriod::Min15,
                            items: Vec::new(),
                            freshness: None,
                            status: FeedDataStatus::SubscribedNoData,
                        },
                        CandlesView {
                            symbol: security,
                            period: crate::KlinePeriod::Min60,
                            items: Vec::new(),
                            freshness: None,
                            status: FeedDataStatus::SubscribedNoData,
                        },
                    ],
                    errors: Vec::new(),
                }
            })
            .collect();

        WatchlistMarketDataView {
            symbol_count: symbols.len(),
            view: MarketDataView { results },
            diagnostics: WatchlistMarketDataViewDiagnostics {
                watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
                group_name: group_name.map(|value| value.to_string()),
                group_found,
                total_candidates: symbols.len(),
                deduped_symbols: symbols.len(),
            },
        }
    }

    fn sample_watchlist_with_candle_error() -> WatchlistMarketDataView {
        let security = Security::new(Market::Us, "AAPL");
        WatchlistMarketDataView {
            symbol_count: 1,
            view: MarketDataView {
                results: vec![MarketDataViewEntry {
                    security: security.clone(),
                    snapshot: Some(BasicQuote {
                        security: security.clone(),
                        name: Some("AAPL".to_string()),
                        is_suspended: false,
                        cur_price: 100.0,
                        last_close_price: 99.0,
                        open_price: 99.5,
                        high_price: 100.5,
                        low_price: 98.5,
                        volume: 10,
                        turnover: 1000.0,
                        turnover_rate: 0.1,
                        amplitude: 0.2,
                        update_time: Some("2026-06-27 12:00:00".to_string()),
                        update_timestamp: Some(1.0),
                    }),
                    snapshot_source: Some(GetSnapshotSource::OpenD),
                    quote_display: Some(MarketDataQuoteDisplay {
                        last: Some("100.000000".to_string()),
                        change: Some("1.000000".to_string()),
                        change_rate: Some("1.010101".to_string()),
                    }),
                    candles: vec![CandlesView {
                        symbol: security,
                        period: crate::KlinePeriod::Min15,
                        items: Vec::new(),
                        freshness: None,
                        status: FeedDataStatus::Failed,
                    }],
                    errors: vec![MarketDataViewError {
                        scope: MarketDataViewErrorScope::Candle(crate::KlinePeriod::Min15),
                        message: "kline failed".to_string(),
                    }],
                }],
            },
            diagnostics: WatchlistMarketDataViewDiagnostics {
                watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
                group_name: None,
                group_found: true,
                total_candidates: 1,
                deduped_symbols: 1,
            },
        }
    }

    fn load_result(
        symbols: &[&str],
        group_name: Option<&str>,
        group_found: bool,
    ) -> super::super::ipc::TuiLoadResult {
        super::super::ipc::TuiLoadResult {
            status: sample_status(4, 2),
            watchlist: sample_watchlist(symbols, group_name, group_found),
        }
    }

    #[test]
    fn current_group_label_defaults_to_all() {
        let app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        assert_eq!(app.current_group_label(), "All");
        assert_eq!(app.current_group(), None);
    }

    #[test]
    fn app_state_initial_load_success() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
        match app.state() {
            ScreenState::Loaded { model, last_error } => {
                assert_eq!(model.rows.len(), 2);
                assert!(last_error.is_none());
            }
            other => panic!("expected loaded state, got {other:?}"),
        }
    }

    #[test]
    fn app_state_initial_load_failure() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Err("offline".to_string()), None);
        match app.state() {
            ScreenState::Error { message } => assert_eq!(message, "offline"),
            other => panic!("expected error state, got {other:?}"),
        }
    }

    #[test]
    fn all_group_maps_to_none_and_named_group_maps_to_some() {
        assert_eq!(normalized_group_input(""), None);
        assert_eq!(normalized_group_input("   "), None);
        assert_eq!(normalized_group_input("Tech"), Some("Tech".to_string()));
        assert_eq!(
            normalized_group_input("  US Growth  "),
            Some("US Growth".to_string())
        );
    }

    #[test]
    fn group_input_begin_cancel_and_apply_work() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        assert!(!app.group_input_active());
        app.apply(Action::BeginGroupInput);
        assert!(app.group_input_active());
        assert_eq!(app.group_input_value(), Some(""));
        app.apply(Action::GroupInputChar('T'));
        app.apply(Action::GroupInputChar('e'));
        app.apply(Action::GroupInputChar('c'));
        app.apply(Action::GroupInputChar('h'));
        assert_eq!(app.group_input_value(), Some("Tech"));
        app.apply(Action::GroupInputBackspace);
        assert_eq!(app.group_input_value(), Some("Tec"));
        app.apply(Action::GroupInputCancel);
        assert!(!app.group_input_active());
    }

    #[test]
    fn named_group_load_commits_current_group_on_success() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&["AAPL"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        assert_eq!(app.current_group(), Some("Tech"));
        assert_eq!(app.current_group_label(), "Tech");
    }

    #[test]
    fn reload_failure_preserves_previous_rows_and_current_group() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&["AAPL", "NVDA"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        app.apply_load_result(Err("reload failed".to_string()), Some("Growth".to_string()));
        match app.state() {
            ScreenState::Loaded { model, last_error } => {
                assert_eq!(model.rows.len(), 2);
                assert_eq!(last_error.as_deref(), Some("reload failed"));
            }
            other => panic!("expected loaded state with preserved rows, got {other:?}"),
        }
        assert_eq!(app.current_group(), Some("Tech"));
        assert_eq!(app.current_group_label(), "Tech");
    }

    #[test]
    fn selection_remains_in_bounds_after_group_reload() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&["AAPL", "NVDA", "MSFT"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        app.apply(Action::MoveDown);
        app.apply(Action::MoveDown);
        assert_eq!(app.selected(), 2);
        app.apply_load_result(
            Ok(load_result(&["AAPL"], Some("Growth"), true)),
            Some("Growth".to_string()),
        );
        assert_eq!(app.selected(), 0);
        assert_eq!(app.current_group(), Some("Growth"));
        assert_eq!(
            app.current_detail().map(|d| d.symbol.as_str()),
            Some("US.AAPL")
        );
    }

    #[test]
    fn selected_detail_updates_when_selection_changes() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
        assert_eq!(
            app.current_detail().map(|d| d.symbol.as_str()),
            Some("US.AAPL")
        );
        app.apply(Action::MoveDown);
        assert_eq!(
            app.current_detail().map(|d| d.symbol.as_str()),
            Some("US.NVDA")
        );
    }

    #[test]
    fn detail_panel_updates_after_group_reload() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&["AAPL", "NVDA"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        app.apply(Action::MoveDown);
        assert_eq!(
            app.current_detail().map(|d| d.symbol.as_str()),
            Some("US.NVDA")
        );
        app.apply_load_result(
            Ok(load_result(&["MSFT"], Some("Growth"), true)),
            Some("Growth".to_string()),
        );
        assert_eq!(app.selected(), 0);
        assert_eq!(
            app.current_detail().map(|d| d.symbol.as_str()),
            Some("US.MSFT")
        );
    }

    #[test]
    fn reload_failure_preserves_prior_detail_context_when_rows_are_preserved() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
        app.apply(Action::MoveDown);
        assert_eq!(
            app.current_detail().map(|d| d.symbol.as_str()),
            Some("US.NVDA")
        );
        app.apply_load_result(Err("reload failed".to_string()), Some("Tech".to_string()));
        assert_eq!(
            app.current_detail().map(|d| d.symbol.as_str()),
            Some("US.NVDA")
        );
        assert_eq!(app.last_error(), Some("reload failed"));
    }

    #[test]
    fn selected_detail_exposes_candle_errors() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(super::super::ipc::TuiLoadResult {
                status: sample_status(4, 2),
                watchlist: sample_watchlist_with_candle_error(),
            }),
            None,
        );
        let detail = app.current_detail().expect("detail");
        assert_eq!(detail.candles[0].error, "kline failed");
        assert!(detail.errors.contains(&"15m: kline failed".to_string()));
    }

    #[test]
    fn group_not_found_success_empty_renders_cleanly() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&[], Some("MissingGroup"), false)),
            Some("MissingGroup".to_string()),
        );
        match app.state() {
            ScreenState::Loaded { model, .. } => {
                assert!(model.rows.is_empty());
                assert_eq!(
                    model.empty_message.as_deref(),
                    Some("Watchlist group not found: MissingGroup")
                );
            }
            other => panic!("expected loaded empty missing-group state, got {other:?}"),
        }
        assert_eq!(app.current_group(), Some("MissingGroup"));
    }

    #[test]
    fn empty_group_success_empty_renders_cleanly() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&[], Some("EmptyGroup"), true)),
            Some("EmptyGroup".to_string()),
        );
        match app.state() {
            ScreenState::Loaded { model, .. } => {
                assert!(model.rows.is_empty());
                assert_eq!(
                    model.empty_message.as_deref(),
                    Some("No watchlist symbols available")
                );
            }
            other => panic!("expected loaded empty group state, got {other:?}"),
        }
        assert_eq!(app.current_group(), Some("EmptyGroup"));
        assert!(app.current_detail().is_none());
    }

    #[test]
    fn toggle_status_and_quit_are_hardened() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        assert!(app.show_status());
        assert!(!app.apply(Action::ToggleStatus));
        assert!(!app.show_status());
        assert!(app.apply(Action::Quit));
    }

    #[test]
    fn empty_watchlist_state_is_loaded_not_error() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&[], None, true)), None);
        match app.state() {
            ScreenState::Loaded { model, .. } => {
                assert!(model.rows.is_empty());
                assert!(app.current_detail().is_none());
                assert_eq!(
                    model.empty_message.as_deref(),
                    Some("No watchlist symbols available")
                );
            }
            other => panic!("expected loaded empty state, got {other:?}"),
        }
    }
}
