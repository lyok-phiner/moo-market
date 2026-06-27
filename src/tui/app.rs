use std::io;

use crossterm::event::{self, Event};
use ratatui::{backend::Backend, Terminal};

use super::{
    input::{map_key_event, Action},
    ipc::TuiIpcClient,
    model::{
        apply_filter, build_group_picker, build_loaded_model, GroupPickerState, LoadedViewModel,
        SelectedSymbolDetail, WatchlistTableRow,
    },
    preferences::{TuiUiPreferences, CURRENT_TUI_PREFS_VERSION},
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
    show_help: bool,
    selected: usize,
    current_group: Option<String>,
    group_picker: Option<GroupPickerState>,
    state: ScreenState,
    filter_query: Option<String>,
    filter_input: Option<String>,
}

impl App {
    pub fn new(client: TuiIpcClient) -> Self {
        Self {
            client,
            show_status: false,
            show_help: false,
            selected: 0,
            current_group: None,
            group_picker: None,
            state: ScreenState::Loading,
            filter_query: None,
            filter_input: None,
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
        self.show_status = prefs.show_status;

        // Group precedence: CLI > prefs > default (All = None)
        if let Some(cli_group) = cli_group_override {
            self.current_group = cli_group;
        } else {
            self.current_group = prefs.last_group.clone();
        }

        // Filter query is stored and applied after load via filter_query field
        self.filter_query = prefs.filter_query.clone();
    }

    /// Build a `TuiUiPreferences` from current app state.
    pub fn current_ui_preferences(&self) -> TuiUiPreferences {
        TuiUiPreferences {
            version: CURRENT_TUI_PREFS_VERSION,
            show_status: self.show_status,
            last_group: self.current_group.clone(),
            filter_query: self.filter_query.clone(),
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
                if let Some(action) = map_key_event(
                    key,
                    self.picker_open(),
                    self.show_help,
                    self.filter_input_open(),
                ) {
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
                if self.picker_open() {
                    if let Some(picker) = &mut self.group_picker {
                        if picker.selected_index > 0 {
                            picker.selected_index -= 1;
                        }
                    }
                } else if self.selected > 0 {
                    self.selected -= 1;
                }
                false
            }
            Action::MoveDown => {
                if self.picker_open() {
                    if let Some(picker) = &mut self.group_picker {
                        let max = picker.items.len().saturating_sub(1);
                        if picker.selected_index < max {
                            picker.selected_index += 1;
                        }
                    }
                } else {
                    let row_count = self.rows_len();
                    if self.selected + 1 < row_count {
                        self.selected += 1;
                    }
                }
                false
            }
            Action::ToggleHelp => {
                // Close picker if open, then toggle help
                if let Some(picker) = &mut self.group_picker {
                    picker.open = false;
                }
                self.show_help = !self.show_help;
                false
            }
            Action::OpenPicker => {
                if !self.picker_open() {
                    // Initialize or reuse existing group picker state
                    let picker = self
                        .group_picker
                        .get_or_insert_with(|| build_group_picker(None, None));
                    picker.open = true;
                    // Set selected index to current group if possible
                    if let Some(current) = &self.current_group {
                        let idx = picker
                            .items
                            .iter()
                            .position(|item| item.group_name.as_deref() == Some(current.as_str()));
                        if let Some(i) = idx {
                            picker.selected_index = i;
                        } else {
                            picker.selected_index = 0;
                        }
                    } else {
                        picker.selected_index = 0;
                    }
                }
                false
            }
            Action::PickerApply => {
                let selected_group = self.picker_selected_group_name();
                if let Some(picker) = &mut self.group_picker {
                    picker.open = false;
                }
                // Apply only if different from current, or if same but we still reload
                // For simplicity, always reload with the selected group
                self.reload_for_group(selected_group);
                false
            }
            Action::BeginFilter => {
                if !self.filter_input_open() {
                    // Seed input with current filter query
                    self.filter_input = Some(self.filter_query.clone().unwrap_or_default());
                }
                false
            }
            Action::FilterChar(ch) => {
                if let Some(buffer) = &mut self.filter_input {
                    buffer.push(ch);
                }
                false
            }
            Action::FilterBackspace => {
                if let Some(buffer) = &mut self.filter_input {
                    buffer.pop();
                }
                false
            }
            Action::FilterApply => {
                if let Some(buffer) = self.filter_input.take() {
                    let trimmed = buffer.trim().to_string();
                    if trimmed.is_empty() {
                        self.filter_query = None;
                    } else {
                        self.filter_query = Some(trimmed);
                    }
                    self.clamp_selection_to_filtered();
                }
                false
            }
            Action::FilterCancel => {
                self.filter_input = None;
                false
            }
            Action::ClearFilter => {
                self.filter_query = None;
                self.filter_input = None;
                self.clamp_selection_to_filtered();
                false
            }
            Action::PickerCancel => {
                if let Some(picker) = &mut self.group_picker {
                    picker.open = false;
                }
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

                // Build group picker from loaded groups data
                let picker = build_group_picker(load.groups.as_ref(), load.groups_error.as_deref());
                self.group_picker = Some(picker);

                self.state = ScreenState::Loaded {
                    model,
                    last_error: None,
                };

                // Reapply filter to fresh data
                self.clamp_selection_to_filtered();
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

    pub fn show_help(&self) -> bool {
        self.show_help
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
        let model = self.current_model()?;
        if let Some(query) = &self.filter_query {
            if query.is_empty() {
                return model.details.get(self.selected);
            }
            let lower = query.to_lowercase();
            model
                .details
                .iter()
                .zip(model.rows.iter())
                .filter(|(detail, row)| {
                    let symbol_match = row.symbol.to_lowercase().contains(&lower);
                    let name_match = detail.name.to_lowercase().contains(&lower);
                    symbol_match || name_match
                })
                .nth(self.selected)
                .map(|(detail, _)| detail)
        } else {
            model.details.get(self.selected)
        }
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

    pub fn picker_open(&self) -> bool {
        self.group_picker.as_ref().map(|p| p.open).unwrap_or(false)
    }

    pub fn picker_state(&self) -> Option<&GroupPickerState> {
        self.group_picker.as_ref()
    }

    pub fn picker_selected_index(&self) -> usize {
        self.group_picker
            .as_ref()
            .map(|p| p.selected_index)
            .unwrap_or(0)
    }

    pub fn picker_selected_group_name(&self) -> Option<String> {
        self.group_picker
            .as_ref()
            .and_then(|p| p.items.get(p.selected_index))
            .and_then(|item| item.group_name.clone())
    }

    pub fn filter_query(&self) -> Option<&str> {
        self.filter_query.as_deref()
    }

    pub fn filter_input_open(&self) -> bool {
        self.filter_input.is_some()
    }

    pub fn filter_input_value(&self) -> Option<&str> {
        self.filter_input.as_deref()
    }

    /// Number of visible (filtered) rows.
    pub fn visible_rows_len(&self) -> usize {
        self.visible_rows().len()
    }

    /// Returns visible rows (filtered or all).
    pub fn visible_rows(&self) -> Vec<WatchlistTableRow> {
        match &self.state {
            ScreenState::Loaded { model, .. } => {
                if let Some(query) = &self.filter_query {
                    let (filtered_rows, _) = apply_filter(&model.rows, &model.details, query);
                    filtered_rows
                } else {
                    model.rows.clone()
                }
            }
            _ => Vec::new(),
        }
    }

    fn rows_len(&self) -> usize {
        self.visible_rows_len()
    }

    fn clamp_selection_to_filtered(&mut self) {
        let max = self.visible_rows_len().saturating_sub(1);
        if self.selected > max {
            self.selected = max;
        }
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
        StartupFeedStatus, WatchlistGroupSummary, WatchlistGroupsDiagnostics,
        WatchlistGroupsSource, WatchlistGroupsView, WatchlistMarketDataView,
        WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource,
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

    fn sample_groups_view() -> WatchlistGroupsView {
        WatchlistGroupsView {
            groups: vec![
                WatchlistGroupSummary {
                    name: "Tech".to_string(),
                    symbol_count: 2,
                },
                WatchlistGroupSummary {
                    name: "AI".to_string(),
                    symbol_count: 1,
                },
            ],
            diagnostics: WatchlistGroupsDiagnostics {
                source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
                total_groups: 2,
                total_symbols: 2,
                deduped_symbols: 2,
                group_metadata_available: true,
            },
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
                    quote_source: None,
                    quote_time: None,
                    market_snapshot: None,
                    fallback_source: None,
                    fallback_reason: None,
                    fallback_time: None,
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
                    quote_source: None,
                    quote_time: None,
                    market_snapshot: None,
                    fallback_source: None,
                    fallback_reason: None,
                    fallback_time: None,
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
            groups: Some(sample_groups_view()),
            groups_error: None,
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
    fn picker_includes_all_and_daemon_groups() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
        let picker = app.picker_state().expect("picker should be initialized");
        assert!(!picker.items.is_empty());
        assert!(picker.items[0].is_all);
        assert_eq!(picker.items[0].group_name, None);
        assert_eq!(picker.items[0].label, "All");
        assert!(!picker.items[1].is_all);
        assert_eq!(picker.items[1].group_name.as_deref(), Some("Tech"));
        assert!(picker.items[1].label.contains("(2)"));
        assert!(!picker.items[2].is_all);
        assert_eq!(picker.items[2].group_name.as_deref(), Some("AI"));
        assert!(picker.items[2].label.contains("(1)"));
    }

    #[test]
    fn picker_opens_and_closes() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
        assert!(!app.picker_open());
        app.apply(Action::OpenPicker);
        assert!(app.picker_open());
        app.apply(Action::PickerCancel);
        assert!(!app.picker_open());
    }

    #[test]
    fn picker_navigation_works() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
        app.apply(Action::OpenPicker);
        assert_eq!(app.picker_selected_index(), 0);
        app.apply(Action::MoveDown);
        assert_eq!(app.picker_selected_index(), 1);
        app.apply(Action::MoveDown);
        assert_eq!(app.picker_selected_index(), 2);
        app.apply(Action::MoveUp);
        assert_eq!(app.picker_selected_index(), 1);
    }

    #[test]
    fn picker_apply_selects_named_group() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&["AAPL"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        assert_eq!(app.current_group(), Some("Tech"));
        // Open picker and move to AI
        app.apply(Action::OpenPicker);
        app.apply(Action::MoveDown);
        app.apply(Action::MoveDown);
        assert_eq!(app.picker_selected_group_name(), Some("AI".to_string()));
        // Apply - this will reload but in test we simulate by directly calling apply_load_result
        app.apply_load_result(
            Ok(load_result(&["NVDA"], Some("AI"), true)),
            Some("AI".to_string()),
        );
        assert_eq!(app.current_group(), Some("AI"));
    }

    #[test]
    fn picker_apply_selects_all() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        // Start with named group
        app.apply_load_result(
            Ok(load_result(&["AAPL"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        assert_eq!(app.current_group(), Some("Tech"));
        // Apply All by loading with None
        app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
        assert_eq!(app.current_group(), None);
        assert_eq!(app.current_group_label(), "All");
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
                groups: Some(sample_groups_view()),
                groups_error: None,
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
        assert!(!app.show_status());
        assert!(!app.apply(Action::ToggleStatus));
        assert!(app.show_status());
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

    #[test]
    fn picker_initialized_with_load_result_groups() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        // Load with None group (All) and with groups
        app.apply_load_result(
            Ok(super::super::ipc::TuiLoadResult {
                status: sample_status(4, 2),
                watchlist: sample_watchlist(&["AAPL", "NVDA"], None, true),
                groups: Some(sample_groups_view()),
                groups_error: None,
            }),
            None,
        );
        let picker = app.picker_state().expect("picker should exist");
        assert_eq!(picker.items.len(), 3); // All + Tech + AI
        assert!(picker.items[0].is_all);
        assert_eq!(picker.items[1].group_name.as_deref(), Some("Tech"));
        assert_eq!(picker.items[2].group_name.as_deref(), Some("AI"));
        assert!(picker.last_error.is_none());
    }

    #[test]
    fn picker_shows_all_when_groups_empty() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(super::super::ipc::TuiLoadResult {
                status: sample_status(4, 2),
                watchlist: sample_watchlist(&["AAPL"], None, true),
                groups: Some(WatchlistGroupsView {
                    groups: Vec::new(),
                    diagnostics: WatchlistGroupsDiagnostics {
                        source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
                        total_groups: 0,
                        total_symbols: 0,
                        deduped_symbols: 0,
                        group_metadata_available: true,
                    },
                }),
                groups_error: None,
            }),
            None,
        );
        let picker = app.picker_state().expect("picker should exist");
        assert_eq!(picker.items.len(), 1); // Only All
        assert!(picker.items[0].is_all);
    }

    #[test]
    fn picker_shows_error_when_groups_fail() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(super::super::ipc::TuiLoadResult {
                status: sample_status(4, 2),
                watchlist: sample_watchlist(&["AAPL"], None, true),
                groups: None,
                groups_error: Some("connection refused".to_string()),
            }),
            None,
        );
        let picker = app.picker_state().expect("picker should exist");
        assert_eq!(picker.items.len(), 1); // Only All
        assert_eq!(picker.last_error.as_deref(), Some("connection refused"));
    }

    #[test]
    fn apply_named_group_after_all() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        // Start with All
        app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
        assert_eq!(app.current_group(), None);
        assert_eq!(app.current_group_label(), "All");
        // Apply named group
        app.apply_load_result(
            Ok(load_result(&["AAPL"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        assert_eq!(app.current_group(), Some("Tech"));
        assert_eq!(app.current_group_label(), "Tech");
    }

    #[test]
    fn cancel_picker_preserves_previous_group() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        // Start with named group
        app.apply_load_result(
            Ok(load_result(&["AAPL"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        assert_eq!(app.current_group(), Some("Tech"));
        // Open picker, navigate, then cancel
        app.apply(Action::OpenPicker);
        assert!(app.picker_open());
        app.apply(Action::MoveDown); // would select AI if navigation is constrained
        app.apply(Action::PickerCancel);
        assert!(!app.picker_open());
        // Cancel should NOT change current group
        assert_eq!(app.current_group(), Some("Tech"));
        assert_eq!(app.current_group_label(), "Tech");
    }

    #[test]
    fn picker_with_metadata_unavailable() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(super::super::ipc::TuiLoadResult {
                status: sample_status(4, 2),
                watchlist: sample_watchlist(&["AAPL"], None, true),
                groups: Some(WatchlistGroupsView {
                    groups: Vec::new(),
                    diagnostics: WatchlistGroupsDiagnostics {
                        source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
                        total_groups: 0,
                        total_symbols: 0,
                        deduped_symbols: 0,
                        group_metadata_available: false,
                    },
                }),
                groups_error: None,
            }),
            None,
        );
        let picker = app.picker_state().expect("picker should exist");
        assert_eq!(picker.items.len(), 1); // Only All
        assert_eq!(
            picker.last_error.as_deref(),
            Some("Group metadata unavailable")
        );
    }

    #[test]
    fn help_toggle_does_not_clear_loaded_rows() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
        assert!(app.current_model().is_some());
        let row_count = app.current_model().unwrap().rows.len();
        // Toggle help on
        app.apply(Action::ToggleHelp);
        assert!(app.show_help());
        // Toggle help off
        app.apply(Action::ToggleHelp);
        assert!(!app.show_help());
        // Rows should still be present
        assert!(app.current_model().is_some());
        assert_eq!(app.current_model().unwrap().rows.len(), row_count);
    }

    #[test]
    fn help_toggle_does_not_change_group() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(
            Ok(load_result(&["AAPL"], Some("Tech"), true)),
            Some("Tech".to_string()),
        );
        assert_eq!(app.current_group(), Some("Tech"));
        app.apply(Action::ToggleHelp);
        assert!(app.show_help());
        assert_eq!(app.current_group(), Some("Tech"));
        app.apply(Action::ToggleHelp);
        assert!(!app.show_help());
        assert_eq!(app.current_group(), Some("Tech"));
    }

    #[test]
    fn help_toggle_closes_picker() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
        // Open picker
        app.apply(Action::OpenPicker);
        assert!(app.picker_open());
        // Toggle help should close picker and open help
        app.apply(Action::ToggleHelp);
        assert!(!app.picker_open());
        assert!(app.show_help());
        // Close help
        app.apply(Action::ToggleHelp);
        assert!(!app.show_help());
    }

    #[test]
    fn help_open_from_loaded_state() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
        assert!(!app.show_help());
        app.apply(Action::ToggleHelp);
        assert!(app.show_help());
        // Selection unchanged
        assert_eq!(app.selected(), 0);
        // Diagnostics visibility unchanged
        assert!(!app.show_status());
    }

    #[test]
    fn help_opens_from_empty_state() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Ok(load_result(&[], None, true)), None);
        assert!(!app.show_help());
        app.apply(Action::ToggleHelp);
        assert!(app.show_help());
    }

    #[test]
    fn help_opens_from_error_state() {
        let client = TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        app.apply_load_result(Err("offline".to_string()), None);
        match app.state() {
            ScreenState::Error { .. } => {}
            other => panic!("expected error state, got {other:?}"),
        }
        assert!(!app.show_help());
        app.apply(Action::ToggleHelp);
        assert!(app.show_help());
    }
}
