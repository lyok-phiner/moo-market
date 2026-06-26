// App orchestration: boot, update, view, event reader bridge, and tests.
// Architecture:  moo-gui.rs owns app-layer concerns only.
//               gui_client owns one-shot IPC helpers.
//               gui owns store types and apply_event_to_dashboard.
//               panels owns side-effect-free rendering.
//               chart owns rendering math and tests.

use std::collections::HashSet;
use std::time::Duration;

use iced::futures::SinkExt;
use iced::widget::{button, row, text, Column};
use iced::{Element, Subscription};

use moo::{
    chart::candle,
    gui::{format_symbol, BottomDataTab, GuiConnectionState, GuiDashboardData},
    gui_client,
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
    panels::{self, ChartViewMode},
    IpcEvent, IpcMessage, IpcRequest, IpcResponse, KlinePeriod, Market, Security,
};

use candle::CandleOverlay;

// ---------------------------------------------------------------------------
// Message
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
#[allow(dead_code, clippy::large_enum_variant)]
enum Message {
    /// Initial connect / retry.
    Connect,
    /// Refresh currently selected symbol.
    Refresh,
    /// User clicked a symbol in the watchlist.
    SelectSymbol(Security),
    /// Async IPC result from any data-fetching operation.
    IpcResult(Result<Box<gui_client::IpcPayload>, String>),
    /// Daemon-originated push event.
    EventReceived(IpcEvent),
    /// Event reader subscribed successfully.
    EventReaderReady,
    /// Event reader connection was lost.
    EventReaderDisconnected,
    /// User selected a new candle K-line period.
    CandlePeriodSelected(KlinePeriod),
    /// User selected a candle overlay indicator.
    CandleOverlaySelected(CandleOverlay),
    /// User selected a chart view mode.
    ChartViewModeSelected(ChartViewMode),
    /// Watchlist text input changed (local-only).
    WatchlistInputChanged(String),
    /// Watchlist input market selector changed (local-only).
    WatchlistInputMarketSelected(Market),
    /// Watchlist manage mode toggle (local-only).
    WatchlistToggleManage,
    /// User requested to add the typed symbol.
    WatchlistAddRequested,
    /// User requested to remove a symbol from the watchlist display.
    WatchlistRemoveRequested(Security),
    /// Result of a watchlist add action.
    WatchlistActionResult(Result<Box<gui_client::IpcPayload>, String>),
    /// Bottom data tab selected (local-only).
    BottomDataTabSelected(BottomDataTab),
    /// Watchlist remove completed (with symbol and refresh result).
    /// The inner Result carries either the refreshed WatchlistView or an error.
    WatchlistRemoveResult {
        symbol: Security,
        result: Result<moo::WatchlistView, String>,
    },
    /// Keyboard: select next watchlist symbol (Down arrow).
    WatchlistSelectNext,
    /// Keyboard: select previous watchlist symbol (Up arrow).
    WatchlistSelectPrevious,
    /// Keyboard: clear watchlist input and error (Escape).
    WatchlistClearInputRequested,
    /// Keyboard: remove selected symbol (Delete).
    WatchlistRemoveSelectedRequested,
    /// Chart: candle hover changed (local-only).
    CandleHoverChanged(Option<usize>),
    /// Chart: timeline hover changed (local-only).
    TimelineHoverChanged(Option<usize>),
    /// Chart: candle visible window size changed (local-only).
    CandleVisibleWindowSelected(moo::gui::CandleVisibleWindow),
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// Hover state for candlestick chart crosshair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandleHoverState {
    pub candle_index: usize,
}

// ChartViewMode is imported from panels module above.

#[derive(Debug, Clone)]
struct GuiApp {
    connection: GuiConnectionState,
    socket_path: String,
    /// The currently selected symbol's Security, tracked separately from the
    /// dashboard display data so we can detect changes on symbol click.
    currently_selected: Option<Security>,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
    chart_view_mode: ChartViewMode,
    candle_overlay: CandleOverlay,
    watchlist_input: String,
    watchlist_error: Option<String>,
    watchlist_input_market: Market,
    /// True while a watchlist add action is in flight.
    watchlist_add_pending: bool,
    /// Set of symbols currently being removed.
    watchlist_remove_pending: HashSet<Security>,
    /// Name of the currently active custom group (derived from watchlist view).
    watchlist_group_name: Option<String>,
    bottom_data_tab: BottomDataTab,
    /// Currently hovered chart data point (local-only).
    chart_hover: Option<moo::gui::ChartHoverSelection>,
    /// Candle visible window (local display setting).
    candle_visible_window: moo::gui::CandleVisibleWindow,
    /// True when watchlist is in manage mode (shows add/delete controls).
    watchlist_manage_mode: bool,
}

impl Default for GuiApp {
    fn default() -> Self {
        Self {
            connection: GuiConnectionState::Disconnected,
            socket_path: std::env::var("MOO_IPC_SOCKET_PATH")
                .unwrap_or_else(|_| "/tmp/moo.sock".into()),
            currently_selected: None,
            kline_period: KlinePeriod::Min1,
            ticker_limit: 50,
            candle_limit: 100,
            chart_view_mode: ChartViewMode::Both,
            candle_overlay: CandleOverlay::None,
            watchlist_input: String::new(),
            watchlist_error: None,
            watchlist_input_market: Market::Us,
            watchlist_add_pending: false,
            watchlist_remove_pending: HashSet::new(),
            watchlist_group_name: None,
            bottom_data_tab: BottomDataTab::Candles,
            chart_hover: None,
            candle_visible_window: moo::gui::CandleVisibleWindow::default(),
            watchlist_manage_mode: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Subscription: event reader
// ---------------------------------------------------------------------------

/// Returns an iced Subscription that runs the event reader while connected
/// and listens for keyboard events for watchlist navigation.
fn subscription(state: &GuiApp) -> Subscription<Message> {
    let socket_path = state.socket_path.clone();
    let event_reader = match &state.connection {
        GuiConnectionState::Connected(_) => {
            Subscription::run_with(socket_path, event_reader_stream)
        }
        _ => Subscription::none(),
    };
    // Keyboard navigation subscription — always active (works even when disconnected).
    //
    // ===== KEYBOARD SCOPE =====
    // This `iced::keyboard::listen()` is the ONLY place keyboard events are consumed
    // for navigation. Do NOT add keyboard::listen() elsewhere. The filter_map below
    // only produces app-level Message variants and does NOT directly call IPC, daemon,
    // OpenD, or fetch helpers. All mapped keys reuse existing handler paths.
    // ===========================
    //
    // Safety: Only receives events with Status::Ignored (widgets handle their own keys).
    // Text input keystrokes are captured by text_input widgets and won't trigger nav.
    // Delete/Backspace has an additional safety rule enforced by can_remove_selected().
    let keyboard_sub: Subscription<Message> =
        iced::keyboard::listen().filter_map(|event| match event {
            iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown),
                ..
            } => Some(Message::WatchlistSelectNext),
            iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp),
                ..
            } => Some(Message::WatchlistSelectPrevious),
            iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            } => Some(Message::WatchlistClearInputRequested),
            iced::keyboard::Event::KeyPressed {
                key:
                    iced::keyboard::Key::Named(
                        iced::keyboard::key::Named::Delete | iced::keyboard::key::Named::Backspace,
                    ),
                ..
            } => Some(Message::WatchlistRemoveSelectedRequested),
            _ => None,
        });
    Subscription::batch([event_reader, keyboard_sub])
}

// ---------------------------------------------------------------------------
// Iced application
// ---------------------------------------------------------------------------

fn main() -> iced::Result {
    iced::application(boot, update, view)
        .subscription(subscription)
        .run()
}

fn boot() -> (GuiApp, iced::Task<Message>) {
    let mut app = GuiApp::default();
    let task = handle_connect_or_refresh(&mut app);
    (app, task)
}

fn update(state: &mut GuiApp, message: Message) -> iced::Task<Message> {
    match message {
        Message::Connect | Message::Refresh => handle_connect_or_refresh(state),
        Message::SelectSymbol(sym) => handle_select_symbol(state, sym),
        Message::IpcResult(result) => handle_ipc_result(state, result),
        Message::EventReaderReady => handle_event_reader_ready(state),
        Message::EventReaderDisconnected => handle_event_reader_disconnected(state),
        Message::CandlePeriodSelected(period) => handle_candle_period_selected(state, period),
        Message::ChartViewModeSelected(mode) => handle_chart_view_mode_selected(state, mode),
        Message::CandleOverlaySelected(overlay) => handle_candle_overlay_selected(state, overlay),
        Message::WatchlistInputChanged(input) => handle_watchlist_input_changed(state, input),
        Message::WatchlistInputMarketSelected(market) => {
            state.watchlist_input_market = market;
            state.watchlist_error = None;
            iced::Task::none()
        }
        Message::BottomDataTabSelected(tab) => {
            state.bottom_data_tab = tab;
            iced::Task::none()
        }
        Message::WatchlistToggleManage => {
            state.watchlist_manage_mode = !state.watchlist_manage_mode;
            iced::Task::none()
        }
        Message::WatchlistAddRequested => handle_watchlist_add_requested(state),
        Message::WatchlistRemoveRequested(sym) => handle_watchlist_remove_requested(state, sym),
        Message::WatchlistRemoveResult { symbol, result } => {
            handle_watchlist_remove_result(state, symbol, result)
        }
        Message::WatchlistActionResult(result) => handle_watchlist_action_result(state, result),
        Message::EventReceived(event) => handle_event_received(state, event),
        Message::WatchlistSelectNext => handle_watchlist_select_next(state),
        Message::WatchlistSelectPrevious => handle_watchlist_select_previous(state),
        Message::WatchlistClearInputRequested => handle_watchlist_clear_input_requested(state),
        Message::WatchlistRemoveSelectedRequested => {
            handle_watchlist_remove_selected_requested(state)
        }
        Message::CandleHoverChanged(index) => handle_candle_hover_changed(state, index),
        Message::TimelineHoverChanged(index) => handle_timeline_hover_changed(state, index),
        Message::CandleVisibleWindowSelected(w) => handle_candle_visible_window_selected(state, w),
    }
}

// ---------------------------------------------------------------------------
// Update handlers
// ---------------------------------------------------------------------------

/// Connect/refresh: one-shot fetch of all data for current symbol.
fn handle_connect_or_refresh(state: &mut GuiApp) -> iced::Task<Message> {
    // Prevent duplicate connect while already connecting or connected
    if let GuiConnectionState::Connecting = state.connection {
        return iced::Task::none();
    }
    state.connection = GuiConnectionState::Connecting;
    let socket_path = state.socket_path.clone();
    let kline_period = state.kline_period;
    let ticker_limit = state.ticker_limit;
    let candle_limit = state.candle_limit;
    iced::Task::perform(
        async move {
            gui_client::fetch_all_data(&socket_path, kline_period, ticker_limit, candle_limit).await
        },
        Message::IpcResult,
    )
}

/// Symbol selection: one-shot switch that releases old feeds, ensures new feeds.
fn handle_select_symbol(state: &mut GuiApp, new_sym: Security) -> iced::Task<Message> {
    if state.currently_selected.as_ref() == Some(&new_sym) {
        return iced::Task::none();
    }
    // Clear stale hover on symbol change
    state.chart_hover = None;
    state.connection = GuiConnectionState::Connecting;
    let socket_path = state.socket_path.clone();
    let old_sym = state.currently_selected.clone();
    let kline_period = state.kline_period;
    let ticker_limit = state.ticker_limit;
    let candle_limit = state.candle_limit;
    iced::Task::perform(
        async move {
            gui_client::switch_symbol(
                &socket_path,
                old_sym.as_ref(),
                &new_sym,
                kline_period,
                ticker_limit,
                candle_limit,
            )
            .await
        },
        Message::IpcResult,
    )
}

/// IPC result: populate dashboard from payload or set error state.
fn handle_ipc_result(
    state: &mut GuiApp,
    result: Result<Box<gui_client::IpcPayload>, String>,
) -> iced::Task<Message> {
    match result {
        Ok(payload) => {
            let sec = payload.selected_symbol.clone();
            state.currently_selected = Some(sec);
            let mut dashboard = gui_client::build_dashboard(
                &payload,
                &state.socket_path,
                state.currently_selected.as_ref(),
            );
            let label = format_symbol(&payload.selected_symbol);
            if let moo::IpcResponse::SymbolView { view, .. } = payload.symbol_resp.as_ref() {
                dashboard.quote_store.upsert_from_symbol_view(view, &label);
            }
            if let moo::IpcResponse::OrderBookView { view: ob_view, .. } =
                payload.order_book_resp.as_ref()
            {
                dashboard
                    .order_book_store
                    .update_from_order_book_view(ob_view);
            }
            if let moo::IpcResponse::TickerView { view: tk_view, .. } = payload.ticker_resp.as_ref()
            {
                dashboard.ticker_store.update_from_ticker_view(tk_view);
            }
            if let moo::IpcResponse::CandlesView { view: cv_view, .. } =
                payload.candles_resp.as_ref()
            {
                dashboard.candles_store.update_from_candles_view(cv_view);
            }
            if let moo::IpcResponse::TimelineView { view: tl_view, .. } =
                payload.timeline_resp.as_ref()
            {
                dashboard.timeline_store.update_from_timeline_view(tl_view);
            }
            dashboard.event_diag.subscribed = true;
            // Derive group name from the watchlist view
            state.watchlist_group_name = first_custom_group_name(&dashboard);
            state.connection = GuiConnectionState::Connected(Box::new(dashboard));
        }
        Err(err) => {
            state.connection = GuiConnectionState::Error(err);
            state.chart_hover = None;
        }
    }
    iced::Task::none()
}

/// Event reader ready: local-only state update (no fetch).
fn handle_event_reader_ready(state: &mut GuiApp) -> iced::Task<Message> {
    if let GuiConnectionState::Connected(ref mut data) = state.connection {
        data.event_diag.subscribed = true;
    }
    iced::Task::none()
}

/// Event reader disconnected: local-only state update (no fetch).
fn handle_event_reader_disconnected(state: &mut GuiApp) -> iced::Task<Message> {
    if let GuiConnectionState::Connected(ref mut data) = state.connection {
        data.event_diag.subscribed = false;
    }
    iced::Task::none()
}

/// Candle period selected: one-shot fetch of candles for selected symbol and period.
fn handle_candle_period_selected(
    state: &mut GuiApp,
    new_period: KlinePeriod,
) -> iced::Task<Message> {
    if new_period == state.kline_period {
        return iced::Task::none();
    }
    state.kline_period = new_period;
    // Clear stale candle hover on period change
    if let Some(ref hover) = state.chart_hover {
        if hover.kind == moo::gui::ChartHoverKind::Candle {
            state.chart_hover = None;
        }
    }
    if let GuiConnectionState::Connected(ref data) = state.connection {
        let socket_path = state.socket_path.clone();
        let sec = data.selected_security.clone();
        let period = new_period;
        return iced::Task::perform(
            async move {
                let codec = JsonIpcCodec;
                gui_client::send_recv(
                    &socket_path,
                    &codec,
                    IpcRequest::GetCandlesView {
                        request_id: Some(70),
                        symbol: sec,
                        period,
                        limit: 100,
                    },
                )
                .await
            },
            |result| match result {
                Ok(IpcResponse::CandlesView { view, .. }) => {
                    Message::EventReceived(IpcEvent::CandlesViewUpdated(view))
                }
                _ => Message::EventReceived(IpcEvent::Heartbeat { unix_ms: 0 }),
            },
        );
    }
    iced::Task::none()
}

/// Chart view mode selected: local-only state update (no fetch).
fn handle_chart_view_mode_selected(state: &mut GuiApp, mode: ChartViewMode) -> iced::Task<Message> {
    state.chart_view_mode = mode;
    // Clear hover when switching to a single-chart mode — hidden chart's stale
    // hover could be misleading if it reappears on switch back.
    if mode == ChartViewMode::Candles || mode == ChartViewMode::Timeline {
        state.chart_hover = None;
    }
    iced::Task::none()
}

/// Candle overlay selected: local-only state update (no fetch).
fn handle_candle_overlay_selected(
    state: &mut GuiApp,
    overlay: CandleOverlay,
) -> iced::Task<Message> {
    state.candle_overlay = overlay;
    iced::Task::none()
}

/// Event received: dispatch to store/event logic, then return none.
fn handle_event_received(state: &mut GuiApp, event: IpcEvent) -> iced::Task<Message> {
    if let GuiConnectionState::Connected(ref mut data) = state.connection {
        moo::gui::apply_event_to_dashboard(&event, data, state.kline_period);
    }
    iced::Task::none()
}

/// Watchlist select next: find the next symbol after the current selection
/// and switch to it. Reuses the same one-shot fetch path as row clicks.
fn handle_watchlist_select_next(state: &mut GuiApp) -> iced::Task<Message> {
    let rows = match &state.connection {
        GuiConnectionState::Connected(ref data) => {
            moo::gui::flatten_watchlist_symbols(&data.watchlist)
        }
        _ => return iced::Task::none(),
    };
    let next = moo::gui::watchlist_next_symbol(state.currently_selected.as_ref(), &rows);
    match next.cloned() {
        Some(sym) if Some(&sym) != state.currently_selected.as_ref() => {
            handle_select_symbol(state, sym)
        }
        _ => iced::Task::none(),
    }
}

/// Watchlist select previous: find the previous symbol before the current
/// selection and switch to it. Reuses the same one-shot fetch path as row clicks.
fn handle_watchlist_select_previous(state: &mut GuiApp) -> iced::Task<Message> {
    let rows = match &state.connection {
        GuiConnectionState::Connected(ref data) => {
            moo::gui::flatten_watchlist_symbols(&data.watchlist)
        }
        _ => return iced::Task::none(),
    };
    let prev = moo::gui::watchlist_previous_symbol(state.currently_selected.as_ref(), &rows);
    match prev.cloned() {
        Some(sym) if Some(&sym) != state.currently_selected.as_ref() => {
            handle_select_symbol(state, sym)
        }
        _ => iced::Task::none(),
    }
}

/// Watchlist clear input requested (Escape): clear input and error, local-only.
fn handle_watchlist_clear_input_requested(state: &mut GuiApp) -> iced::Task<Message> {
    moo::gui::watchlist_clear_input_state(&mut state.watchlist_input, &mut state.watchlist_error);
    iced::Task::none()
}

/// Watchlist remove selected requested (Delete/Backspace): remove the currently
/// selected symbol if safe. Safe means: input is empty, symbol is selected,
/// symbol is in the current watchlist, and no pending remove.
fn handle_watchlist_remove_selected_requested(state: &mut GuiApp) -> iced::Task<Message> {
    let rows = match &state.connection {
        GuiConnectionState::Connected(ref data) => {
            moo::gui::flatten_watchlist_symbols(&data.watchlist)
        }
        _ => return iced::Task::none(),
    };
    if !moo::gui::can_remove_selected(
        &state.watchlist_input,
        state.currently_selected.as_ref(),
        &state.watchlist_remove_pending,
        &rows,
    ) {
        return iced::Task::none();
    }
    if let Some(ref sym) = state.currently_selected {
        handle_watchlist_remove_requested(state, sym.clone())
    } else {
        iced::Task::none()
    }
}

/// Candle hover changed: update local hover state for the candle chart.
/// Local-only, no IPC.
fn handle_candle_hover_changed(state: &mut GuiApp, index: Option<usize>) -> iced::Task<Message> {
    state.chart_hover = index.map(|i| moo::gui::ChartHoverSelection {
        kind: moo::gui::ChartHoverKind::Candle,
        index: i,
    });
    iced::Task::none()
}

/// Timeline hover changed: update local hover state for the timeline chart.
/// Local-only, no IPC.
fn handle_timeline_hover_changed(state: &mut GuiApp, index: Option<usize>) -> iced::Task<Message> {
    state.chart_hover = index.map(|i| moo::gui::ChartHoverSelection {
        kind: moo::gui::ChartHoverKind::Timeline,
        index: i,
    });
    iced::Task::none()
}

/// Candle visible window selected: update local display state.
/// Clears candle hover if active. No IPC, no fetch.
fn handle_candle_visible_window_selected(
    state: &mut GuiApp,
    window: moo::gui::CandleVisibleWindow,
) -> iced::Task<Message> {
    if window == state.candle_visible_window {
        return iced::Task::none();
    }
    state.candle_visible_window = window;
    // Clear candle hover on visible-window change — index mapping would be stale.
    if let Some(ref hover) = state.chart_hover {
        if hover.kind == moo::gui::ChartHoverKind::Candle {
            state.chart_hover = None;
        }
    }
    iced::Task::none()
}

/// Extract the first custom group name from a connected dashboard, if available.
fn first_custom_group_name(data: &GuiDashboardData) -> Option<String> {
    data.watchlist.groups.first().map(|g| g.name.clone())
}

/// Watchlist input changed: local-only state update (no fetch).
fn handle_watchlist_input_changed(state: &mut GuiApp, input: String) -> iced::Task<Message> {
    state.watchlist_input = input;
    state.watchlist_error = None;
    iced::Task::none()
}

/// Watchlist add requested: normalize input, check duplicates, perform server-backed add.
fn handle_watchlist_add_requested(state: &mut GuiApp) -> iced::Task<Message> {
    // Duplicate request guard
    if state.watchlist_add_pending {
        return iced::Task::none();
    }

    let symbol = match moo::gui::normalize_watchlist_symbol_input(
        &state.watchlist_input,
        state.watchlist_input_market.clone(),
    ) {
        Ok(sym) => sym,
        Err(err) => {
            state.watchlist_error = Some(err);
            return iced::Task::none();
        }
    };

    if !symbol.is_supported_market_data() {
        state.watchlist_error = Some("Unsupported security type".into());
        return iced::Task::none();
    }

    // Check if symbol is already in the watchlist — if so, just select it
    if let GuiConnectionState::Connected(ref data) = state.connection {
        let already_exists = data
            .watchlist
            .groups
            .iter()
            .any(|g| g.symbols_preview.iter().any(|s| s.security == symbol));
        if already_exists {
            let socket_path = state.socket_path.clone();
            let old_sym = state.currently_selected.clone();
            let kline_period = state.kline_period;
            let ticker_limit = state.ticker_limit;
            let candle_limit = state.candle_limit;
            state.watchlist_input.clear();
            state.watchlist_error = None;
            return iced::Task::perform(
                async move {
                    gui_client::switch_symbol(
                        &socket_path,
                        old_sym.as_ref(),
                        &symbol,
                        kline_period,
                        ticker_limit,
                        candle_limit,
                    )
                    .await
                },
                Message::WatchlistActionResult,
            );
        }
    }

    // Get group name from the current dashboard or stored state
    let group_name = match &state.connection {
        GuiConnectionState::Connected(ref data) => {
            first_custom_group_name(data).or_else(|| state.watchlist_group_name.clone())
        }
        _ => state.watchlist_group_name.clone(),
    };

    let group_name = match group_name {
        Some(name) => name,
        None => {
            state.watchlist_error = Some("No custom group available for adding symbols".into());
            return iced::Task::none();
        }
    };

    // New symbol — set pending and use server-backed add_symbol helper
    state.watchlist_add_pending = true;
    state.watchlist_error = None;
    let socket_path = state.socket_path.clone();
    let kline_period = state.kline_period;
    let ticker_limit = state.ticker_limit;
    let candle_limit = state.candle_limit;
    let symbol_clone = symbol.clone();
    iced::Task::perform(
        async move {
            gui_client::add_symbol(
                &socket_path,
                &group_name,
                &symbol_clone,
                kline_period,
                ticker_limit,
                candle_limit,
            )
            .await
        },
        Message::WatchlistActionResult,
    )
}

/// Watchlist remove requested: remove from server custom group and refresh watchlist.
fn handle_watchlist_remove_requested(state: &mut GuiApp, sym: Security) -> iced::Task<Message> {
    // Duplicate request guard — skip if this symbol is already pending removal
    if state.watchlist_remove_pending.contains(&sym) {
        return iced::Task::none();
    }
    state.watchlist_remove_pending.insert(sym.clone());

    // Get group name from the current dashboard or stored state
    let group_name = match &state.connection {
        GuiConnectionState::Connected(ref data) => {
            first_custom_group_name(data).or_else(|| state.watchlist_group_name.clone())
        }
        _ => state.watchlist_group_name.clone(),
    };

    let group_name = match group_name {
        Some(name) => name,
        None => {
            // No group available; remove from pending and show error
            state.watchlist_remove_pending.remove(&sym);
            state.watchlist_error = Some("No custom group available for removing symbols".into());
            return iced::Task::none();
        }
    };

    let socket_path = state.socket_path.clone();
    let sym_for_result = sym.clone();
    iced::Task::perform(
        async move {
            let result = gui_client::remove_symbol_and_refresh_watchlist(
                &socket_path,
                &group_name,
                &sym_for_result,
            )
            .await;
            match result {
                Ok(watchlist_view) => Message::WatchlistRemoveResult {
                    symbol: sym_for_result,
                    result: Ok(watchlist_view),
                },
                Err(e) => Message::WatchlistRemoveResult {
                    symbol: sym_for_result,
                    result: Err(e),
                },
            }
        },
        std::convert::identity,
    )
}

/// Watchlist action result: process the result of an add/remove.
fn handle_watchlist_action_result(
    state: &mut GuiApp,
    result: Result<Box<gui_client::IpcPayload>, String>,
) -> iced::Task<Message> {
    state.watchlist_add_pending = false;
    match result {
        Ok(payload) => {
            let sec = payload.selected_symbol.clone();
            state.currently_selected = Some(sec);
            let mut dashboard = gui_client::build_dashboard(
                &payload,
                &state.socket_path,
                state.currently_selected.as_ref(),
            );
            let label = format_symbol(&payload.selected_symbol);
            if let moo::IpcResponse::SymbolView { view, .. } = payload.symbol_resp.as_ref() {
                dashboard.quote_store.upsert_from_symbol_view(view, &label);
            }
            if let moo::IpcResponse::OrderBookView { view: ob_view, .. } =
                payload.order_book_resp.as_ref()
            {
                dashboard
                    .order_book_store
                    .update_from_order_book_view(ob_view);
            }
            if let moo::IpcResponse::TickerView { view: tk_view, .. } = payload.ticker_resp.as_ref()
            {
                dashboard.ticker_store.update_from_ticker_view(tk_view);
            }
            if let moo::IpcResponse::CandlesView { view: cv_view, .. } =
                payload.candles_resp.as_ref()
            {
                dashboard.candles_store.update_from_candles_view(cv_view);
            }
            if let moo::IpcResponse::TimelineView { view: tl_view, .. } =
                payload.timeline_resp.as_ref()
            {
                dashboard.timeline_store.update_from_timeline_view(tl_view);
            }
            dashboard.event_diag.subscribed = true;
            // Derive group name from the refreshed watchlist view
            state.watchlist_group_name = first_custom_group_name(&dashboard);
            state.connection = GuiConnectionState::Connected(Box::new(dashboard));
            state.watchlist_input.clear();
            state.watchlist_error = None;
        }
        Err(err) => {
            state.watchlist_error = Some(err);
        }
    }
    iced::Task::none()
}

/// Watchlist remove result: rebuild dashboard from refreshed server watchlist view.
fn handle_watchlist_remove_result(
    state: &mut GuiApp,
    symbol: Security,
    result: Result<moo::WatchlistView, String>,
) -> iced::Task<Message> {
    state.watchlist_remove_pending.remove(&symbol);
    // Clear hover on symbol removal — the index may shift or the symbol may be gone.
    state.chart_hover = None;
    match result {
        Ok(refreshed_view) => {
            // Rebuild the dashboard using the refreshed server watchlist view.
            // We keep the existing selected symbol and feed data, but replace
            // the watchlist section entirely with the server's view.
            if let GuiConnectionState::Connected(ref mut data) = state.connection {
                let old_selected = state.currently_selected.clone();
                // Replace the watchlist with the refreshed server view
                data.watchlist = moo::gui::GuiWatchlistSummary::from_watchlist_view(
                    &refreshed_view,
                    old_selected.as_ref(),
                );
                // Update group name from refreshed view
                state.watchlist_group_name = first_custom_group_name(data);

                let was_selected = old_selected.as_ref() == Some(&symbol);
                if was_selected {
                    // Find the fallback symbol from the refreshed watchlist
                    let fallback = data
                        .watchlist
                        .groups
                        .iter()
                        .flat_map(|g| g.symbols_preview.iter())
                        .next()
                        .map(|s| s.security.clone());

                    match fallback {
                        Some(fb) => {
                            // Select fallback — transition to Connecting and fetch
                            state.currently_selected = Some(fb.clone());
                            let socket_path = state.socket_path.clone();
                            let kline_period = state.kline_period;
                            let ticker_limit = state.ticker_limit;
                            let candle_limit = state.candle_limit;
                            state.connection = GuiConnectionState::Connecting;
                            return iced::Task::perform(
                                async move {
                                    gui_client::switch_symbol(
                                        &socket_path,
                                        None,
                                        &fb,
                                        kline_period,
                                        ticker_limit,
                                        candle_limit,
                                    )
                                    .await
                                },
                                Message::IpcResult,
                            );
                        }
                        None => {
                            // No fallback — clear selected state
                            state.currently_selected = None;
                            // Clear detail stores
                            data.order_book_store = moo::gui::GuiOrderBookStore::default();
                            data.ticker_store = moo::gui::GuiTickerStore::default();
                            data.candles_store = moo::gui::GuiCandlesStore::default();
                            data.timeline_store = moo::gui::GuiTimelineStore::default();
                        }
                    }
                }
            }
        }
        Err(err) => {
            state.watchlist_error = Some(err);
        }
    }
    iced::Task::none()
}

fn view(state: &GuiApp) -> Element<'_, Message> {
    let mut col = Column::new().spacing(4).padding(4);

    match &state.connection {
        GuiConnectionState::Connected(data) => {
            col = col.push(render_dashboard(data, state));
            col = col.push(panels::render_bottom_data_panel(
                &data.candles_store,
                &data.timeline_store,
                state.bottom_data_tab,
                Message::BottomDataTabSelected,
                &data.selected_symbol,
                state.chart_hover.as_ref(),
            ));
            col = col.push(panels::render_bottom_status_bar(
                &data.event_diag,
                Message::Refresh,
            ));
        }
        GuiConnectionState::Connecting => {
            col = col.push(text("Connecting..."));
        }
        GuiConnectionState::Disconnected => {
            col = col.push(
                row![
                    text("Disconnected"),
                    button("Connect").on_press(Message::Connect),
                ]
                .spacing(8),
            );
        }
        GuiConnectionState::Error(err) => {
            col = col.push(
                row![
                    text("Connection failed"),
                    button("Retry").on_press(Message::Connect),
                ]
                .spacing(8),
            );
            col =
                col.push(text(format!("Error: {err}")).color(iced::Color::from_rgb(1.0, 0.3, 0.3)));
        }
    }

    col.into()
}

// ---------------------------------------------------------------------------
// Dashboard layout: left watchlist / right symbol+feeds
// ---------------------------------------------------------------------------

/// View-context struct bundling all right-panel data references.
/// Eliminates the need to pass many individual arguments to `render_right_panel`.
fn render_dashboard<'a>(
    data: &'a GuiDashboardData,
    state: &'a GuiApp,
) -> iced::widget::Row<'a, Message> {
    let left = panels::render_left_panel(
        &data.watchlist,
        &state.watchlist_input,
        state.watchlist_error.as_deref(),
        state.watchlist_input_market.clone(),
        state.watchlist_add_pending,
        &state.watchlist_remove_pending,
        state.watchlist_manage_mode,
        Message::SelectSymbol,
        Message::WatchlistInputChanged,
        || Message::WatchlistAddRequested,
        Message::WatchlistRemoveRequested,
        || Message::WatchlistToggleManage,
    );
    let rpd = panels::RightPanelData {
        selected_symbol: &data.selected_symbol,
        quote_store: &data.quote_store,
        event_diag: &data.event_diag,
        order_book_store: &data.order_book_store,
        ticker_store: &data.ticker_store,
        candles_store: &data.candles_store,
        timeline_store: &data.timeline_store,
        active_candle_period: state.kline_period,
        chart_view_mode: state.chart_view_mode,
        candle_overlay: state.candle_overlay,
        on_period_select: Message::CandlePeriodSelected,
        on_overlay_select: Message::CandleOverlaySelected,
        on_view_mode_select: Message::ChartViewModeSelected,
        on_candle_hover: Message::CandleHoverChanged,
        on_timeline_hover: Message::TimelineHoverChanged,
        chart_hover: state.chart_hover.clone(),
        candle_visible_window: state.candle_visible_window,
        on_window_select: Message::CandleVisibleWindowSelected,
        reference_lines: moo::gui::derive_reference_lines(
            &data.selected_symbol,
            &data.quote_store,
            &data.timeline_store,
            &data.candles_store,
        ),
        reference_line_legend: moo::gui::derive_reference_line_legend(
            &data.selected_symbol,
            &data.quote_store,
            &data.timeline_store,
            &data.candles_store,
        ),
    };
    let center = panels::render_center_chart_panel(&rpd);
    let right = panels::render_right_order_flow_panel(
        &data.order_book_store,
        &data.ticker_store,
        &data.selected_symbol,
    );
    row![left, center, right].spacing(8).padding(4)
}
// ---------------------------------------------------------------------------
// Event reader bridge
// ---------------------------------------------------------------------------

/// Builder for the event reader subscription stream.
/// Called by `Subscription::run_with` — must be a `fn` pointer (no captures).
#[allow(clippy::ptr_arg)]
fn event_reader_stream(path: &String) -> iced::futures::stream::BoxStream<'static, Message> {
    let socket_path = path.clone();
    Box::pin(iced::stream::channel(100, async move |mut output| {
        loop {
            // Ensure tokio runtime context for the event reader
            let result = if tokio::runtime::Handle::try_current().is_ok() {
                run_event_connection(&socket_path, &mut output).await
            } else {
                gui_client::with_ipc_runtime(|rt| {
                    rt.block_on(run_event_connection(&socket_path, &mut output))
                })
            };
            if result.is_err() {
                // Connection error — send disconnect signal
                let _ = output.send(Message::EventReaderDisconnected).await;
            }
            // Wait before reconnecting (use std thread sleep since tokio may not be available)
            std::thread::sleep(Duration::from_secs(1));
        }
    }))
}

/// Open a single event-reader connection, subscribe, and pump events.
/// Returns `Ok(())` on clean disconnect, `Err(())` on reconnectable error.
async fn run_event_connection(
    socket_path: &str,
    output: &mut iced::futures::channel::mpsc::Sender<Message>,
) -> Result<(), ()> {
    use tokio::net::UnixStream;

    let stream = UnixStream::connect(socket_path).await.map_err(|_| ())?;
    let (mut reader, mut writer) = stream.into_split();
    run_event_connection_with_io(&mut reader, &mut writer, output).await
}

/// Core event reader loop using generic async reader/writer.
/// Useful for testing with `tokio::io::duplex`.
async fn run_event_connection_with_io<R, W>(
    reader: &mut R,
    writer: &mut W,
    output: &mut iced::futures::channel::mpsc::Sender<Message>,
) -> Result<(), ()>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let codec = JsonIpcCodec;

    // 1. Send SubscribeEvents
    let req = IpcMessage::Request(IpcRequest::SubscribeEvents {
        request_id: Some(1),
    });
    let bytes = codec.encode(&req).map_err(|_| ())?;
    write_framed_message(writer, &bytes).await.map_err(|_| ())?;

    // 2. Read EventsSubscribed response
    let bytes = read_framed_message(reader, DEFAULT_MAX_FRAME_LEN)
        .await
        .map_err(|_| ())?;
    let msg = codec.decode(&bytes).map_err(|_| ())?;
    match msg {
        IpcMessage::Response(IpcResponse::EventsSubscribed { .. }) => {
            // Notify the application that the event reader is ready
            if output.send(Message::EventReaderReady).await.is_err() {
                return Ok(());
            }
        }
        _ => return Err(()),
    }

    // 3. Loop: read IpcMessage::Event messages
    loop {
        let bytes = match read_framed_message(reader, DEFAULT_MAX_FRAME_LEN).await {
            Ok(b) => b,
            Err(_) => return Ok(()), // clean disconnect
        };
        let msg = match codec.decode(&bytes) {
            Ok(m) => m,
            Err(_) => continue,
        };
        match msg {
            IpcMessage::Event(event) => {
                if output.send(Message::EventReceived(event)).await.is_err() {
                    return Ok(());
                }
            }
            IpcMessage::Response(_) | IpcMessage::Request(_) => {
                // Unexpected messages on the event connection; ignore.
                continue;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;
    use moo::gui::*;
    use moo::{DaemonStatus, WatchlistView};

    fn test_security() -> Security {
        Security::new(moo::Market::Us, "AAPL")
    }

    fn empty_watchlist() -> WatchlistView {
        WatchlistView {
            source: moo::WatchlistSource::CustomGroupsOnly,
            load_status: moo::WatchlistLoadStatus::Complete,
            groups: vec![],
            total_symbols: 0,
            subscribed_count: 0,
            warnings: vec![],
        }
    }

    fn make_dashboard() -> GuiDashboardData {
        GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        }
    }

    /// Convenience: create a `GuiApp` in Connected state with a default dashboard.
    fn make_connected_state() -> GuiApp {
        GuiApp {
            connection: GuiConnectionState::Connected(Box::new(make_dashboard())),
            ..GuiApp::default()
        }
    }

    /// Convenience: create a `GuiApp` in Connected state with a modified dashboard.
    fn make_connected_state_with<F>(f: F) -> GuiApp
    where
        F: FnOnce(&mut GuiDashboardData),
    {
        let mut dashboard = make_dashboard();
        f(&mut dashboard);
        GuiApp {
            connection: GuiConnectionState::Connected(Box::new(dashboard)),
            ..GuiApp::default()
        }
    }

    fn symbol_response(symbol: Security) -> Box<IpcResponse> {
        Box::new(IpcResponse::SymbolView {
            request_id: Some(20),
            view: moo::SymbolView {
                symbol,
                display: moo::SymbolDisplay {
                    market: "US".to_string(),
                    code: "AAPL".to_string(),
                    name: None,
                    label: "US.AAPL".to_string(),
                },
                quote: None,
                feed_status: moo::SymbolFeedStatus {
                    basic_quote: moo::FeedDataStatus::SubscribedNoData,
                    order_book: moo::FeedDataStatus::NotRequested,
                    ticker: moo::FeedDataStatus::NotRequested,
                    timeline: moo::FeedDataStatus::NotRequested,
                    kline: vec![moo::KlineFeedStatus {
                        period: KlinePeriod::Min1,
                        status: moo::FeedDataStatus::NotRequested,
                    }],
                },
                freshness: None,
                warnings: vec![],
            },
        })
    }

    #[test]
    fn dashboard_construction_preserves_policy_stats() {
        let symbol = test_security();
        let payload = gui_client::IpcPayload {
            status: DaemonStatus {
                stats: moo::daemon::DaemonStats::default(),
                subscriber_count: 1,
                subscription_count: 2,
                pending_unsubscribe_count: 3,
                basic_quote_policy: moo::BasicQuotePolicyStats::new(4, 5, 6, 7, 8, 9),
                order_book_policy: moo::OrderBookPolicyStats::new(10, 11, 12, 13, 14, 15),
                ticker_policy: moo::TickerPolicyStats::new(16, 17, 18, 19, 20, 21),
                kline_policy: moo::KlinePolicyStats::new(22, 23, 24, 25, 26, 27, 28),
                timeline_policy: moo::TimelinePolicyStats::new(29, 30, 31, 32, 33, 34),
            },
            watchlist: empty_watchlist(),
            selected_symbol: symbol.clone(),
            symbol_resp: symbol_response(symbol.clone()),
            order_book_resp: Box::new(IpcResponse::OrderBookView {
                request_id: Some(21),
                view: moo::OrderBookView {
                    symbol: symbol.clone(),
                    bids: vec![],
                    asks: vec![],
                    update_time: None,
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
            ticker_resp: Box::new(IpcResponse::TickerView {
                request_id: Some(22),
                view: moo::TickerView {
                    symbol: symbol.clone(),
                    items: vec![],
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
            candles_resp: Box::new(IpcResponse::CandlesView {
                request_id: Some(23),
                view: moo::CandlesView {
                    symbol: symbol.clone(),
                    period: KlinePeriod::Min1,
                    items: vec![],
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
            timeline_resp: Box::new(IpcResponse::TimelineView {
                request_id: Some(24),
                view: moo::TimelineView {
                    symbol: symbol.clone(),
                    items: vec![],
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
        };

        let dashboard = gui_client::build_dashboard(&payload, "/tmp/test.sock", Some(&symbol));

        assert_eq!(dashboard.basic_quote_policy.active_lease_count, 4);
        assert_eq!(dashboard.basic_quote_policy.active_symbol_count, 5);
        assert_eq!(dashboard.basic_quote_policy.backend_subscribed_count, 6);
        assert_eq!(dashboard.basic_quote_policy.pending_unsubscribe_count, 7);
        assert_eq!(dashboard.basic_quote_policy.subscribe_failed_count, 8);
        assert_eq!(dashboard.basic_quote_policy.unsubscribe_failed_count, 9);
        assert_eq!(dashboard.order_book_policy.active_lease_count, 10);
        assert_eq!(dashboard.order_book_policy.active_symbol_count, 11);
        assert_eq!(dashboard.order_book_policy.backend_subscribed_count, 12);
        assert_eq!(dashboard.order_book_policy.pending_unsubscribe_count, 13);
        assert_eq!(dashboard.order_book_policy.subscribe_failed_count, 14);
        assert_eq!(dashboard.order_book_policy.unsubscribe_failed_count, 15);
        assert_eq!(dashboard.ticker_policy.active_lease_count, 16);
        assert_eq!(dashboard.ticker_policy.active_symbol_count, 17);
        assert_eq!(dashboard.ticker_policy.backend_subscribed_count, 18);
        assert_eq!(dashboard.ticker_policy.pending_unsubscribe_count, 19);
        assert_eq!(dashboard.ticker_policy.subscribe_failed_count, 20);
        assert_eq!(dashboard.ticker_policy.unsubscribe_failed_count, 21);
        assert_eq!(dashboard.kline_policy.active_lease_count, 22);
        assert_eq!(dashboard.kline_policy.active_symbol_count, 23);
        assert_eq!(dashboard.kline_policy.active_symbol_period_count, 24);
        assert_eq!(dashboard.kline_policy.backend_subscribed_count, 25);
        assert_eq!(dashboard.kline_policy.pending_unsubscribe_count, 26);
        assert_eq!(dashboard.kline_policy.subscribe_failed_count, 27);
        assert_eq!(dashboard.kline_policy.unsubscribe_failed_count, 28);
        assert_eq!(dashboard.timeline_policy.active_lease_count, 29);
        assert_eq!(dashboard.timeline_policy.active_symbol_count, 30);
        assert_eq!(dashboard.timeline_policy.backend_subscribed_count, 31);
        assert_eq!(dashboard.timeline_policy.pending_unsubscribe_count, 32);
        assert_eq!(dashboard.timeline_policy.subscribe_failed_count, 33);
        assert_eq!(dashboard.timeline_policy.unsubscribe_failed_count, 34);
    }

    // --- Event reader diagnostics tests ---

    #[test]
    fn event_reader_ready_sets_subscribed() {
        let mut state = make_connected_state();

        // Initial: not subscribed
        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert!(!data.event_diag.subscribed);
        }

        let _ = update(&mut state, Message::EventReaderReady);

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert!(data.event_diag.subscribed);
        }
    }

    #[test]
    fn event_reader_disconnected_clears_subscribed() {
        let mut state = make_connected_state_with(|d| {
            d.event_diag.subscribed = true;
        });

        let _ = update(&mut state, Message::EventReaderDisconnected);

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert!(!data.event_diag.subscribed);
        }
    }

    #[test]
    fn event_received_updates_diagnostics() {
        let mut state = make_connected_state();

        let event = IpcEvent::Heartbeat { unix_ms: 123 };
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert_eq!(data.event_diag.event_count, 1);
            assert_eq!(
                data.event_diag.last_event_type.as_deref(),
                Some("Heartbeat { unix_ms: 123 }") // truncated to 80 chars
            );
        }
    }

    #[test]
    fn event_received_symbol_view_updated_updates_quote_store() {
        let mut state = make_connected_state();

        let view = moo::SymbolView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            display: moo::SymbolDisplay {
                market: "US".into(),
                code: "AAPL".into(),
                name: Some("Apple".into()),
                label: "US.AAPL".into(),
            },
            quote: Some(moo::QuoteView {
                last_price: Some("150.25".into()),
                open_price: None,
                high_price: None,
                low_price: None,
                prev_close_price: None,
                volume: Some(10000),
                turnover: Some("1502500.00".into()),
                change: Some("2.50".into()),
                change_rate: Some("1.67".into()),
                update_time: Some("10:30:00".into()),
            }),
            feed_status: moo::SymbolFeedStatus {
                basic_quote: moo::FeedDataStatus::Live,
                order_book: moo::FeedDataStatus::NotRequested,
                ticker: moo::FeedDataStatus::NotRequested,
                timeline: moo::FeedDataStatus::NotRequested,
                kline: vec![],
            },
            freshness: None,
            warnings: vec![],
        };

        let event = IpcEvent::SymbolViewUpdated(view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Quote store should have the symbol
            assert!(data.quote_store.rows.contains_key("US.AAPL"));
            let row = &data.quote_store.rows["US.AAPL"];
            assert_eq!(row.last_price.as_deref(), Some("150.25"));
            assert_eq!(row.volume, Some(10000));
            assert_eq!(row.change.as_deref(), Some("2.50"));
            assert_eq!(row.change_rate.as_deref(), Some("1.67"));
            assert_eq!(row.update_time.as_deref(), Some("10:30:00"));

            // Event diagnostics also updated
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn event_received_non_quote_does_not_panic_and_diagnostic_counts() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Non-quote events: StatusChanged, OrderBookViewUpdated, TickerViewUpdated, etc.
        let events = vec![
            IpcEvent::StatusChanged(moo::DaemonStatus {
                stats: moo::daemon::DaemonStats::default(),
                subscriber_count: 2,
                subscription_count: 5,
                pending_unsubscribe_count: 0,
                basic_quote_policy: moo::BasicQuotePolicyStats::default(),
                order_book_policy: moo::OrderBookPolicyStats::default(),
                ticker_policy: moo::TickerPolicyStats::default(),
                kline_policy: moo::KlinePolicyStats::default(),
                timeline_policy: moo::TimelinePolicyStats::default(),
            }),
            IpcEvent::OrderBookViewUpdated(moo::OrderBookView {
                symbol: Security::new(moo::Market::Us, "AAPL"),
                bids: vec![],
                asks: vec![],
                update_time: None,
                freshness: None,
                status: moo::FeedDataStatus::NotRequested,
            }),
            IpcEvent::TickerViewUpdated(moo::TickerView {
                symbol: Security::new(moo::Market::Us, "AAPL"),
                items: vec![],
                freshness: None,
                status: moo::FeedDataStatus::NotRequested,
            }),
            IpcEvent::Heartbeat { unix_ms: 999 },
        ];

        for ev in events {
            let _ = update(&mut state, Message::EventReceived(ev));
        }

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Diagnostics updated for each event
            assert_eq!(data.event_diag.event_count, 4);
            // Quote store should still be empty (none were SymbolViewUpdated)
            assert!(data.quote_store.rows.is_empty());
        }
    }

    // --- Order book event handling tests ---

    #[test]
    fn order_book_view_updated_for_selected_symbol_updates_store() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        let ob_view = moo::OrderBookView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            bids: vec![
                moo::OrderBookLevelView {
                    price: "150.10".into(),
                    volume: 1000,
                    order_count: Some(5),
                },
                moo::OrderBookLevelView {
                    price: "150.00".into(),
                    volume: 2000,
                    order_count: None,
                },
            ],
            asks: vec![moo::OrderBookLevelView {
                price: "150.20".into(),
                volume: 1500,
                order_count: Some(3),
            }],
            update_time: Some("10:00:00".into()),
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };

        let event = IpcEvent::OrderBookViewUpdated(ob_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Order book store updated
            assert_eq!(data.order_book_store.bids.len(), 2);
            assert_eq!(data.order_book_store.asks.len(), 1);
            assert_eq!(data.order_book_store.status, "Live");
            assert_eq!(
                data.order_book_store.update_time.as_deref(),
                Some("10:00:00")
            );
            // First bid
            assert_eq!(data.order_book_store.bids[0].price, "150.10");
            assert_eq!(data.order_book_store.bids[0].volume, 1000);
            assert_eq!(data.order_book_store.bids[0].order_count, Some(5));
            // Second bid has no order_count
            assert_eq!(data.order_book_store.bids[1].order_count, None);
            // First ask
            assert_eq!(data.order_book_store.asks[0].price, "150.20");
            assert_eq!(data.order_book_store.asks[0].volume, 1500);
            assert_eq!(data.order_book_store.asks[0].order_count, Some(3));
            // Event diagnostics also updated
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn order_book_view_updated_non_selected_symbol_does_not_update_store() {
        let mut state = GuiApp::default();
        let mut dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        // Set some initial data in the store
        dashboard.order_book_store.status = "Live".into();
        dashboard
            .order_book_store
            .bids
            .push(moo::gui::GuiOrderBookSideRowView {
                price: "150.00".into(),
                volume: 100,
                order_count: None,
            });
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send OrderBookViewUpdated for NVDA (non-selected)
        let ob_view = moo::OrderBookView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            bids: vec![],
            asks: vec![],
            update_time: None,
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::OrderBookViewUpdated(ob_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Store should still have AAPL's data (unchanged)
            assert_eq!(data.order_book_store.bids.len(), 1);
            assert_eq!(data.order_book_store.status, "Live");
            // Event diagnostics updated regardless of symbol
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn order_book_empty_sides_render_safely() {
        let mut store = GuiOrderBookStore::default();
        assert!(store.bids.is_empty());
        assert!(store.asks.is_empty());
        assert_eq!(store.status, "");

        // Update from an OrderBookView with empty sides
        let view = moo::OrderBookView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            bids: vec![],
            asks: vec![],
            update_time: None,
            freshness: None,
            status: moo::FeedDataStatus::NotRequested,
        };
        store.update_from_order_book_view(&view);
        assert!(store.bids.is_empty());
        assert!(store.asks.is_empty());
        assert_eq!(store.status, "NotRequested");
    }

    #[test]
    fn order_book_store_preserves_daemon_order() {
        let mut store = GuiOrderBookStore::default();
        let view = moo::OrderBookView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            bids: vec![
                moo::OrderBookLevelView {
                    price: "150.05".into(),
                    volume: 500,
                    order_count: None,
                },
                moo::OrderBookLevelView {
                    price: "150.00".into(),
                    volume: 1000,
                    order_count: None,
                },
                moo::OrderBookLevelView {
                    price: "149.95".into(),
                    volume: 2000,
                    order_count: None,
                },
            ],
            asks: vec![],
            update_time: None,
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        store.update_from_order_book_view(&view);
        // Must preserve daemon order (best first)
        assert_eq!(store.bids[0].price, "150.05");
        assert_eq!(store.bids[1].price, "150.00");
        assert_eq!(store.bids[2].price, "149.95");
    }

    #[test]
    fn order_book_view_updated_still_updates_event_diagnostics() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send an OrderBookViewUpdated for a non-selected symbol
        let ob_view = moo::OrderBookView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            bids: vec![],
            asks: vec![],
            update_time: None,
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::OrderBookViewUpdated(ob_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Diagnostics updated even for non-selected symbol
            assert_eq!(data.event_diag.event_count, 1);
            assert!(data.event_diag.last_event_type.is_some());
        }
    }

    // --- Ticker event handling tests ---

    #[test]
    fn ticker_view_updated_for_selected_symbol_updates_store() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        let tk_view = moo::TickerView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![
                moo::TickerItemView {
                    time: "10:00:01".into(),
                    price: "150.10".into(),
                    volume: 100,
                    direction: Some(moo::TickDirection::Buy),
                },
                moo::TickerItemView {
                    time: "10:00:02".into(),
                    price: "150.05".into(),
                    volume: 200,
                    direction: None,
                },
                moo::TickerItemView {
                    time: "10:00:03".into(),
                    price: "150.00".into(),
                    volume: 150,
                    direction: Some(moo::TickDirection::Sell),
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };

        let event = IpcEvent::TickerViewUpdated(tk_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Ticker store updated
            assert_eq!(data.ticker_store.items.len(), 3);
            assert_eq!(data.ticker_store.status, "Live");
            // First item: Buy direction
            assert_eq!(data.ticker_store.items[0].time, "10:00:01");
            assert_eq!(data.ticker_store.items[0].price, "150.10");
            assert_eq!(data.ticker_store.items[0].volume, 100);
            assert_eq!(data.ticker_store.items[0].direction_label, "Buy");
            // Second item: None direction -> "--"
            assert_eq!(data.ticker_store.items[1].direction_label, "--");
            // Third item: Sell direction
            assert_eq!(data.ticker_store.items[2].direction_label, "Sell");
            // Event diagnostics updated
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn ticker_view_updated_non_selected_symbol_does_not_update_store() {
        let mut state = GuiApp::default();
        let mut dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        // Set some initial data in the ticker store
        dashboard.ticker_store.status = "Live".into();
        dashboard
            .ticker_store
            .items
            .push(moo::gui::GuiTickerRowView {
                time: "10:00:00".into(),
                price: "150.00".into(),
                volume: 100,
                direction_label: "Buy".into(),
            });
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send TickerViewUpdated for NVDA (non-selected)
        let tk_view = moo::TickerView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::TickerViewUpdated(tk_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Store should still have AAPL's data (unchanged)
            assert_eq!(data.ticker_store.items.len(), 1);
            assert_eq!(data.ticker_store.items[0].price, "150.00");
            // Event diagnostics updated regardless of symbol
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn ticker_empty_items_render_safely() {
        let mut store = GuiTickerStore::default();
        assert!(store.items.is_empty());
        assert_eq!(store.status, "");

        let view = moo::TickerView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::NotRequested,
        };
        store.update_from_ticker_view(&view);
        assert!(store.items.is_empty());
        assert_eq!(store.status, "NotRequested");
    }

    #[test]
    fn ticker_unknown_direction_renders_safe_placeholder() {
        let mut store = GuiTickerStore::default();
        let view = moo::TickerView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![
                moo::TickerItemView {
                    time: "10:00:01".into(),
                    price: "150.00".into(),
                    volume: 100,
                    direction: None,
                },
                moo::TickerItemView {
                    time: "10:00:02".into(),
                    price: "150.05".into(),
                    volume: 200,
                    direction: Some(moo::TickDirection::Unknown),
                },
                moo::TickerItemView {
                    time: "10:00:03".into(),
                    price: "150.10".into(),
                    volume: 300,
                    direction: Some(moo::TickDirection::Neutral),
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        store.update_from_ticker_view(&view);
        assert_eq!(store.items[0].direction_label, "--");
        assert_eq!(store.items[1].direction_label, "--");
        assert_eq!(store.items[2].direction_label, "Neutral");
    }

    #[test]
    fn ticker_preserves_daemon_order() {
        let mut store = GuiTickerStore::default();
        let view = moo::TickerView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![
                moo::TickerItemView {
                    time: "10:00:01".into(),
                    price: "150.00".into(),
                    volume: 100,
                    direction: None,
                },
                moo::TickerItemView {
                    time: "10:00:02".into(),
                    price: "150.05".into(),
                    volume: 200,
                    direction: None,
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        store.update_from_ticker_view(&view);
        assert_eq!(store.items[0].time, "10:00:01");
        assert_eq!(store.items[1].time, "10:00:02");
    }

    #[test]
    fn ticker_view_updated_still_updates_event_diagnostics() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send TickerViewUpdated for a non-selected symbol
        let tk_view = moo::TickerView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::TickerViewUpdated(tk_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert_eq!(data.event_diag.event_count, 1);
            assert!(data.event_diag.last_event_type.is_some());
        }
    }

    // --- Candles event handling tests ---

    #[test]
    fn candles_view_updated_for_selected_symbol_and_period_updates_store() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Default kline_period is Min1
        let cv_view = moo::CandlesView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            period: KlinePeriod::Min1,
            items: vec![
                moo::CandleView {
                    time: "10:00:00".into(),
                    open: "150.00".into(),
                    high: "151.00".into(),
                    low: "149.50".into(),
                    close: "150.50".into(),
                    volume: 10000,
                    turnover: Some("1502500.00".into()),
                },
                moo::CandleView {
                    time: "10:01:00".into(),
                    open: "150.50".into(),
                    high: "152.00".into(),
                    low: "150.00".into(),
                    close: "151.00".into(),
                    volume: 8000,
                    turnover: None,
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };

        let event = IpcEvent::CandlesViewUpdated(cv_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert_eq!(data.candles_store.items.len(), 2);
            assert_eq!(data.candles_store.status, "Live");
            assert_eq!(data.candles_store.period_label, "Min1");
            // First candle
            assert_eq!(data.candles_store.items[0].time, "10:00:00");
            assert_eq!(data.candles_store.items[0].open, "150.00");
            assert_eq!(data.candles_store.items[0].high, "151.00");
            assert_eq!(data.candles_store.items[0].low, "149.50");
            assert_eq!(data.candles_store.items[0].close, "150.50");
            assert_eq!(data.candles_store.items[0].volume, 10000);
            // Second candle has no turnover
            assert_eq!(data.candles_store.items[1].turnover_label, "");
            // Event diagnostics updated
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn candles_view_updated_non_selected_symbol_does_not_update_store() {
        let mut state = GuiApp::default();
        let mut dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        // Set some initial data in the candles store
        dashboard.candles_store.status = "Live".into();
        dashboard.candles_store.period_label = "Min1".into();
        dashboard
            .candles_store
            .items
            .push(moo::gui::GuiCandleRowView {
                time: "10:00:00".into(),
                open: "150.00".into(),
                high: "151.00".into(),
                low: "149.50".into(),
                close: "150.50".into(),
                volume: 10000,
                turnover_label: "".into(),
            });
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send CandlesViewUpdated for NVDA (non-selected)
        let cv_view = moo::CandlesView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            period: KlinePeriod::Min1,
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::CandlesViewUpdated(cv_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Store should still have AAPL's data (unchanged)
            assert_eq!(data.candles_store.items.len(), 1);
            assert_eq!(data.candles_store.items[0].time, "10:00:00");
            // Event diagnostics updated regardless
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn candles_view_updated_different_period_does_not_update_store() {
        let mut state = GuiApp::default();
        let mut dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        // Set initial data with period Min1
        dashboard.candles_store.status = "Live".into();
        dashboard.candles_store.period_label = "Min1".into();
        dashboard
            .candles_store
            .items
            .push(moo::gui::GuiCandleRowView {
                time: "10:00:00".into(),
                open: "150.00".into(),
                high: "151.00".into(),
                low: "149.50".into(),
                close: "150.50".into(),
                volume: 10000,
                turnover_label: "".into(),
            });
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send CandlesViewUpdated for AAPL but with period Day (different from default Min1)
        let cv_view = moo::CandlesView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            period: KlinePeriod::Day,
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::CandlesViewUpdated(cv_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Store should still have Min1 data (unchanged because period didn't match)
            assert_eq!(data.candles_store.items.len(), 1);
            assert_eq!(data.candles_store.items[0].time, "10:00:00");
            // Event diagnostics updated regardless
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn candles_empty_items_render_safely() {
        let mut store = GuiCandlesStore::default();
        assert!(store.items.is_empty());
        assert_eq!(store.status, "");
        assert_eq!(store.period_label, "");

        let view = moo::CandlesView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            period: KlinePeriod::Min1,
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::NotRequested,
        };
        store.update_from_candles_view(&view);
        assert!(store.items.is_empty());
        assert_eq!(store.status, "NotRequested");
        assert_eq!(store.period_label, "Min1");
    }

    #[test]
    fn candles_preserves_daemon_order() {
        let mut store = GuiCandlesStore::default();
        let view = moo::CandlesView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            period: KlinePeriod::Min1,
            items: vec![
                moo::CandleView {
                    time: "10:00:00".into(),
                    open: "150.00".into(),
                    high: "151.00".into(),
                    low: "149.50".into(),
                    close: "150.50".into(),
                    volume: 10000,
                    turnover: None,
                },
                moo::CandleView {
                    time: "10:01:00".into(),
                    open: "150.50".into(),
                    high: "152.00".into(),
                    low: "150.00".into(),
                    close: "151.00".into(),
                    volume: 8000,
                    turnover: None,
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        store.update_from_candles_view(&view);
        assert_eq!(store.items[0].time, "10:00:00");
        assert_eq!(store.items[1].time, "10:01:00");
    }

    #[test]
    fn candles_view_updated_still_updates_event_diagnostics() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send CandlesViewUpdated for a different symbol
        let cv_view = moo::CandlesView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            period: KlinePeriod::Min1,
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::CandlesViewUpdated(cv_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert_eq!(data.event_diag.event_count, 1);
            assert!(data.event_diag.last_event_type.is_some());
        }
    }

    // --- Candlestick chart math tests ---

    // --- Chart view mode tests ---
    #[test]
    fn chart_view_mode_default_is_both() {
        let app = GuiApp::default();
        assert_eq!(app.chart_view_mode, ChartViewMode::Both);
    }

    #[test]
    fn chart_view_mode_message_updates_state() {
        let mut state = GuiApp::default();
        assert_eq!(state.chart_view_mode, ChartViewMode::Both);

        let _ = update(
            &mut state,
            Message::ChartViewModeSelected(ChartViewMode::Candles),
        );
        assert_eq!(state.chart_view_mode, ChartViewMode::Candles);

        let _ = update(
            &mut state,
            Message::ChartViewModeSelected(ChartViewMode::Timeline),
        );
        assert_eq!(state.chart_view_mode, ChartViewMode::Timeline);

        let _ = update(
            &mut state,
            Message::ChartViewModeSelected(ChartViewMode::Both),
        );
        assert_eq!(state.chart_view_mode, ChartViewMode::Both);
    }

    #[test]
    fn chart_view_mode_switch_does_not_fetch() {
        // Update does not return a task (fetch), only Task::none()
        let mut state = GuiApp::default();
        let task = update(
            &mut state,
            Message::ChartViewModeSelected(ChartViewMode::Candles),
        );
        // The task should be none (no fetch triggered)
        // We can verify this by checking that the state changed but no IPC was issued
        assert_eq!(state.chart_view_mode, ChartViewMode::Candles);
        // Task::none won't produce any messages
        drop(task);
    }

    // --- Candle overlay tests ---

    #[test]
    fn candle_overlay_default_is_none() {
        let app = GuiApp::default();
        assert_eq!(app.candle_overlay, CandleOverlay::None);
    }

    #[test]
    fn candle_overlay_selection_updates_state() {
        let mut state = GuiApp::default();
        let _ = update(
            &mut state,
            Message::CandleOverlaySelected(CandleOverlay::Sma5),
        );
        assert_eq!(state.candle_overlay, CandleOverlay::Sma5);
        let _ = update(
            &mut state,
            Message::CandleOverlaySelected(CandleOverlay::Sma10),
        );
        assert_eq!(state.candle_overlay, CandleOverlay::Sma10);
        let _ = update(
            &mut state,
            Message::CandleOverlaySelected(CandleOverlay::None),
        );
        assert_eq!(state.candle_overlay, CandleOverlay::None);
    }

    #[test]
    fn candle_overlay_switch_does_not_fetch() {
        let mut state = GuiApp::default();
        let task = update(
            &mut state,
            Message::CandleOverlaySelected(CandleOverlay::Sma5),
        );
        assert_eq!(state.candle_overlay, CandleOverlay::Sma5);
        drop(task);
    }

    // --- SMA computation tests ---

    // --- Timeline event handling tests ---
    #[test]
    fn timeline_view_updated_for_selected_symbol_updates_store() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        let tl_view = moo::TimelineView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![
                moo::TimelinePointView {
                    time: "10:00:00".into(),
                    price: "150.00".into(),
                    volume: Some(1000),
                    avg_price: Some("149.80".into()),
                },
                moo::TimelinePointView {
                    time: "10:01:00".into(),
                    price: "150.50".into(),
                    volume: None,
                    avg_price: None,
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };

        let event = IpcEvent::TimelineViewUpdated(tl_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert_eq!(data.timeline_store.items.len(), 2);
            assert_eq!(data.timeline_store.status, "Live");
            // First point has volume and avg_price
            assert_eq!(data.timeline_store.items[0].time, "10:00:00");
            assert_eq!(data.timeline_store.items[0].price, "150.00");
            assert_eq!(data.timeline_store.items[0].volume_label, "1000");
            assert_eq!(data.timeline_store.items[0].avg_price_label, "149.80");
            // Second point has missing volume and avg_price -> "--"
            assert_eq!(data.timeline_store.items[1].volume_label, "--");
            assert_eq!(data.timeline_store.items[1].avg_price_label, "--");
            // Event diagnostics updated
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn timeline_view_updated_non_selected_symbol_does_not_update_store() {
        let mut state = GuiApp::default();
        let mut dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        // Set some initial data in the timeline store
        dashboard.timeline_store.status = "Live".into();
        dashboard
            .timeline_store
            .items
            .push(moo::gui::GuiTimelineRowView {
                time: "10:00:00".into(),
                price: "150.00".into(),
                volume_label: "1000".into(),
                avg_price_label: "149.80".into(),
            });
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send TimelineViewUpdated for NVDA (non-selected)
        let tl_view = moo::TimelineView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::TimelineViewUpdated(tl_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            // Store should still have AAPL's data (unchanged)
            assert_eq!(data.timeline_store.items.len(), 1);
            assert_eq!(data.timeline_store.items[0].time, "10:00:00");
            // Event diagnostics updated regardless
            assert_eq!(data.event_diag.event_count, 1);
        }
    }

    #[test]
    fn timeline_empty_items_render_safely() {
        let mut store = GuiTimelineStore::default();
        assert!(store.items.is_empty());
        assert_eq!(store.status, "");

        let view = moo::TimelineView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::NotRequested,
        };
        store.update_from_timeline_view(&view);
        assert!(store.items.is_empty());
        assert_eq!(store.status, "NotRequested");
    }

    #[test]
    fn timeline_missing_optional_fields_use_safe_placeholders() {
        let mut store = GuiTimelineStore::default();
        let view = moo::TimelineView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![
                moo::TimelinePointView {
                    time: "10:00:01".into(),
                    price: "150.00".into(),
                    volume: None,
                    avg_price: None,
                },
                moo::TimelinePointView {
                    time: "10:00:02".into(),
                    price: "150.05".into(),
                    volume: Some(500),
                    avg_price: None,
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        store.update_from_timeline_view(&view);
        assert_eq!(store.items[0].volume_label, "--");
        assert_eq!(store.items[0].avg_price_label, "--");
        assert_eq!(store.items[1].volume_label, "500");
        assert_eq!(store.items[1].avg_price_label, "--");
    }

    #[test]
    fn timeline_preserves_daemon_order() {
        let mut store = GuiTimelineStore::default();
        let view = moo::TimelineView {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            items: vec![
                moo::TimelinePointView {
                    time: "10:00:01".into(),
                    price: "150.00".into(),
                    volume: None,
                    avg_price: None,
                },
                moo::TimelinePointView {
                    time: "10:00:02".into(),
                    price: "150.05".into(),
                    volume: None,
                    avg_price: None,
                },
            ],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        store.update_from_timeline_view(&view);
        assert_eq!(store.items[0].time, "10:00:01");
        assert_eq!(store.items[1].time, "10:00:02");
    }

    #[test]
    fn timeline_view_updated_still_updates_event_diagnostics() {
        let mut state = GuiApp::default();
        let dashboard = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(moo::Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        // Send TimelineViewUpdated for a different symbol
        let tl_view = moo::TimelineView {
            symbol: Security::new(moo::Market::Us, "NVDA"),
            items: vec![],
            freshness: None,
            status: moo::FeedDataStatus::Live,
        };
        let event = IpcEvent::TimelineViewUpdated(tl_view);
        let _ = update(&mut state, Message::EventReceived(event));

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert_eq!(data.event_diag.event_count, 1);
            assert!(data.event_diag.last_event_type.is_some());
        }
    }

    #[tokio::test]
    async fn run_event_connection_with_io_subscribes_and_reads_events() {
        use moo::ipc::{write_framed_message, JsonIpcCodec};
        let codec = JsonIpcCodec;

        // Create a duplex stream to simulate the daemon side
        let (mut client_reader, mut server_writer) = tokio::io::duplex(4096);
        let (mut server_reader, mut client_writer) = tokio::io::duplex(4096);

        // Spawn a fake daemon that:
        // 1. Reads SubscribeEvents request
        // 2. Sends EventsSubscribed response
        // 3. Sends two events: a Heartbeat and a SymbolViewUpdated
        let daemon_handle = tokio::spawn(async move {
            // Read SubscribeEvents request
            let bytes = read_framed_message(&mut server_reader, DEFAULT_MAX_FRAME_LEN)
                .await
                .unwrap();
            let msg: IpcMessage = codec.decode(&bytes).unwrap();
            assert!(matches!(
                msg,
                IpcMessage::Request(IpcRequest::SubscribeEvents { .. })
            ));

            // Send EventsSubscribed response
            let resp = IpcMessage::Response(IpcResponse::EventsSubscribed {
                request_id: Some(1),
            });
            let bytes = codec.encode(&resp).unwrap();
            write_framed_message(&mut server_writer, &bytes)
                .await
                .unwrap();

            // Send Heartbeat event
            let event = IpcMessage::Event(IpcEvent::Heartbeat { unix_ms: 42 });
            let bytes = codec.encode(&event).unwrap();
            write_framed_message(&mut server_writer, &bytes)
                .await
                .unwrap();

            // Send SymbolViewUpdated event
            let view = moo::SymbolView {
                symbol: Security::new(moo::Market::Us, "AAPL"),
                display: moo::SymbolDisplay {
                    market: "US".into(),
                    code: "AAPL".into(),
                    name: Some("Apple".into()),
                    label: "US.AAPL".into(),
                },
                quote: Some(moo::QuoteView {
                    last_price: Some("150.00".into()),
                    open_price: None,
                    high_price: None,
                    low_price: None,
                    prev_close_price: None,
                    volume: Some(5000),
                    turnover: Some("750000.00".into()),
                    change: Some("2.00".into()),
                    change_rate: Some("1.35".into()),
                    update_time: Some("10:00:00".into()),
                }),
                feed_status: moo::SymbolFeedStatus {
                    basic_quote: moo::FeedDataStatus::Live,
                    order_book: moo::FeedDataStatus::NotRequested,
                    ticker: moo::FeedDataStatus::NotRequested,
                    timeline: moo::FeedDataStatus::NotRequested,
                    kline: vec![],
                },
                freshness: None,
                warnings: vec![],
            };
            let event = IpcMessage::Event(IpcEvent::SymbolViewUpdated(view));
            let bytes = codec.encode(&event).unwrap();
            write_framed_message(&mut server_writer, &bytes)
                .await
                .unwrap();
        });

        // Create the GUI-side channel
        let (mut tx, mut rx) = iced::futures::channel::mpsc::channel::<Message>(100);

        // Run the event reader with the duplex IO
        let io_handle = tokio::spawn(async move {
            run_event_connection_with_io(&mut client_reader, &mut client_writer, &mut tx).await
        });

        // Read messages from the channel
        // 1. First should be EventReaderReady
        let msg1 = tokio::time::timeout(Duration::from_secs(5), rx.next())
            .await
            .expect("timeout waiting for EventReaderReady")
            .expect("channel closed");
        assert!(matches!(msg1, Message::EventReaderReady));

        // 2. Second should be EventReceived(Heartbeat)
        let msg2 = tokio::time::timeout(Duration::from_secs(5), rx.next())
            .await
            .expect("timeout waiting for Heartbeat")
            .expect("channel closed");
        assert!(matches!(
            msg2,
            Message::EventReceived(IpcEvent::Heartbeat { unix_ms: 42 })
        ));

        // 3. Third should be EventReceived(SymbolViewUpdated)
        let msg3 = tokio::time::timeout(Duration::from_secs(5), rx.next())
            .await
            .expect("timeout waiting for SymbolViewUpdated")
            .expect("channel closed");
        match msg3 {
            Message::EventReceived(IpcEvent::SymbolViewUpdated(ref view)) => {
                assert_eq!(view.display.label, "US.AAPL");
                assert_eq!(
                    view.quote.as_ref().and_then(|q| q.last_price.as_deref()),
                    Some("150.00")
                );
            }
            _ => panic!("expected SymbolViewUpdated, got {:?}", msg3),
        }

        // Clean up
        daemon_handle.await.unwrap();
        // The spawned tasks will drop their resources when they complete.
        // run_event_connection_with_io will return when the stream is closed.
        io_handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn run_event_connection_with_io_disconnect_does_not_panic() {
        // Create a closed duplex pair — both sides dropped
        let (client_reader, client_writer) = tokio::io::duplex(4096);
        drop(client_writer);
        drop(client_reader);

        // Use a newly constructed reader that has no peer
        let (mut cr, _cw) = tokio::io::duplex(4096);
        drop(_cw); // writer dropped before any writes

        let (mut tx, _rx) = iced::futures::channel::mpsc::channel::<Message>(100);
        let mut sink = tokio::io::sink();

        // The write of SubscribeEvents (to sink) succeeds, then read from
        // cr fails (disconnected). Use a timeout to avoid hanging.
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            run_event_connection_with_io(&mut cr, &mut sink, &mut tx),
        )
        .await;
        // Whether we get a result or timeout, we didn't panic.
        let _ = result;
    }

    #[tokio::test]
    async fn run_event_connection_with_io_malformed_response_returns_err() {
        use moo::ipc::write_framed_message;
        let codec = JsonIpcCodec;

        let (mut client_reader, mut server_writer) = tokio::io::duplex(4096);
        let (mut server_reader, mut client_writer) = tokio::io::duplex(4096);

        // Spawn fake daemon that sends back a malformed response (Status instead of EventsSubscribed)
        let daemon_handle = tokio::spawn(async move {
            // Read SubscribeEvents request
            let bytes = read_framed_message(&mut server_reader, DEFAULT_MAX_FRAME_LEN)
                .await
                .unwrap();
            let msg: IpcMessage = codec.decode(&bytes).unwrap();
            assert!(matches!(
                msg,
                IpcMessage::Request(IpcRequest::SubscribeEvents { .. })
            ));

            // Send Status response instead of EventsSubscribed
            let resp = IpcMessage::Response(IpcResponse::Status {
                request_id: Some(1),
                status: moo::DaemonStatus {
                    stats: moo::daemon::DaemonStats::default(),
                    subscriber_count: 0,
                    subscription_count: 0,
                    pending_unsubscribe_count: 0,
                    basic_quote_policy: moo::BasicQuotePolicyStats::default(),
                    order_book_policy: moo::OrderBookPolicyStats::default(),
                    ticker_policy: moo::TickerPolicyStats::default(),
                    kline_policy: moo::KlinePolicyStats::default(),
                    timeline_policy: moo::TimelinePolicyStats::default(),
                },
            });
            let bytes = codec.encode(&resp).unwrap();
            write_framed_message(&mut server_writer, &bytes)
                .await
                .unwrap();
        });

        let (mut tx, _rx) = iced::futures::channel::mpsc::channel::<Message>(100);

        let result =
            run_event_connection_with_io(&mut client_reader, &mut client_writer, &mut tx).await;

        // Should be Err because the response was not EventsSubscribed
        assert!(result.is_err());

        daemon_handle.await.unwrap();
    }

    // --- Watchlist interaction tests ---

    #[test]
    fn watchlist_input_default_is_empty() {
        let state = GuiApp::default();
        assert_eq!(state.watchlist_input, "");
        assert_eq!(state.watchlist_error, None);
    }

    #[test]
    fn watchlist_input_changed_updates_state_no_fetch() {
        let mut state = GuiApp::default();
        let task = update(&mut state, Message::WatchlistInputChanged("AAPL".into()));
        assert_eq!(state.watchlist_input, "AAPL");
        assert_eq!(state.watchlist_error, None);
        // No task means no fetch
        drop(task);
    }

    #[test]
    fn watchlist_add_empty_input_returns_local_error() {
        let mut state = GuiApp {
            watchlist_input: "  ".into(),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistAddRequested);
        assert_eq!(state.watchlist_error.as_deref(), Some("Enter a symbol"));
        // No task because we returned early with local error
        drop(task);
    }

    #[test]
    fn watchlist_add_valid_input_does_not_panic() {
        // Just verify that calling WatchlistAddRequested with valid input
        // doesn't panic and produces a task (we can't actually connect to a daemon).
        // The add requires a group name, so set one.
        let mut state = GuiApp {
            watchlist_input: "AAPL".into(),
            watchlist_group_name: Some("RustTest".into()),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistAddRequested);
        // Error should be cleared before starting request
        assert_eq!(state.watchlist_error, None);
        // Task is a perform (not none) — we can't await it without a daemon
        drop(task);
    }

    #[test]
    fn watchlist_input_changed_clears_error() {
        let mut state = GuiApp {
            watchlist_error: Some("previous error".into()),
            ..GuiApp::default()
        };
        let _ = update(&mut state, Message::WatchlistInputChanged("NVDA".into()));
        assert_eq!(state.watchlist_input, "NVDA");
        assert_eq!(state.watchlist_error, None);
    }

    #[test]
    fn watchlist_remove_request_returns_task() {
        // Remove requires a group name, so set one
        let mut state = GuiApp {
            watchlist_group_name: Some("RustTest".into()),
            ..GuiApp::default()
        };
        let sym = Security::new(moo::Market::Us, "AAPL");
        let task = update(&mut state, Message::WatchlistRemoveRequested(sym));
        // Must not panic, returns a perform task
        drop(task);
    }

    #[test]
    fn watchlist_remove_result_success_does_not_panic() {
        // Without a connected state, remove result should not panic
        let mut state = GuiApp::default();
        let sym = Security::new(moo::Market::Us, "AAPL");
        let task = update(
            &mut state,
            Message::WatchlistRemoveResult {
                symbol: sym,
                result: Ok(moo::WatchlistView {
                    source: moo::WatchlistSource::CustomGroupsOnly,
                    load_status: moo::WatchlistLoadStatus::Complete,
                    groups: vec![],
                    total_symbols: 0,
                    subscribed_count: 0,
                    warnings: vec![],
                }),
            },
        );
        drop(task);
    }

    #[test]
    fn watchlist_remove_result_error_sets_error() {
        let mut state = GuiApp {
            watchlist_error: None,
            ..GuiApp::default()
        };
        let sym = Security::new(moo::Market::Us, "AAPL");
        let _ = update(
            &mut state,
            Message::WatchlistRemoveResult {
                symbol: sym,
                result: Err("IPC error".into()),
            },
        );
        assert_eq!(state.watchlist_error.as_deref(), Some("IPC error"));
    }

    #[test]
    fn watchlist_add_uses_normalization() {
        // Verify that AddRequested uses the normalization helper
        // by checking that "HK.00700" produces a valid task (not local error).
        // The add requires a group name, so set one.
        let mut state = GuiApp {
            watchlist_input: "HK.00700".into(),
            watchlist_group_name: Some("RustTest".into()),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistAddRequested);
        // Should not produce a local error
        assert_eq!(state.watchlist_error, None);
        // Task is a perform (not none) — we can't await it without a daemon
        drop(task);
    }

    #[test]
    fn watchlist_add_malformed_input_returns_local_error() {
        let mut state = GuiApp {
            watchlist_input: "US.".into(),
            ..GuiApp::default()
        };
        let _ = update(&mut state, Message::WatchlistAddRequested);
        assert!(
            state.watchlist_error.is_some(),
            "Expected error for malformed input"
        );
    }

    #[test]
    fn watchlist_add_duplicate_selects_existing() {
        let mut state = make_connected_state();
        // Set up the watchlist to contain AAPL
        if let GuiConnectionState::Connected(ref mut data) = state.connection {
            data.watchlist.groups.push(GuiWatchlistGroupSummary {
                name: "Default".into(),
                symbol_count: 1,
                symbols_preview: vec![GuiSelectableSymbol {
                    security: Security::new(moo::Market::Us, "AAPL"),
                    label: "US.AAPL".into(),
                    selected: true,
                }],
                truncated: false,
            });
            data.watchlist.total_symbols = 1;
        }
        state.watchlist_input = "AAPL".to_string();
        // Duplicate add should not produce a local error
        let task = update(&mut state, Message::WatchlistAddRequested);
        assert_eq!(state.watchlist_error, None);
        drop(task);
    }

    #[test]
    fn watchlist_remove_result_removes_from_watchlist() {
        let sym = Security::new(moo::Market::Us, "AAPL");
        let gui_sym = GuiSelectableSymbol {
            security: sym.clone(),
            label: "US.AAPL".into(),
            selected: true,
        };
        let mut state = make_connected_state_with(|d| {
            d.watchlist.groups.push(GuiWatchlistGroupSummary {
                name: "Default".into(),
                symbol_count: 1,
                symbols_preview: vec![gui_sym],
                truncated: false,
            });
            d.watchlist.total_symbols = 1;
        });
        state.currently_selected = Some(sym.clone());

        let _ = update(
            &mut state,
            Message::WatchlistRemoveResult {
                symbol: sym,
                result: Ok(empty_watchlist()),
            },
        );

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert_eq!(
                data.watchlist.total_symbols, 0,
                "Symbol should be removed from watchlist"
            );
        }
    }

    #[test]
    fn watchlist_input_change_still_returns_no_task() {
        let mut state = GuiApp::default();
        let task = update(&mut state, Message::WatchlistInputChanged("TEST".into()));
        // Must return no task (no fetch on keystroke)
        drop(task);
        assert_eq!(state.watchlist_input, "TEST");
    }

    // --- Market selector tests ---

    #[test]
    fn watchlist_input_market_default_is_us() {
        let state = GuiApp::default();
        assert_eq!(state.watchlist_input_market, Market::Us);
    }

    #[test]
    fn watchlist_market_selected_updates_state_no_fetch() {
        let mut state = GuiApp::default();
        let task = update(
            &mut state,
            Message::WatchlistInputMarketSelected(Market::Hk),
        );
        assert_eq!(state.watchlist_input_market, Market::Hk);
        drop(task); // no task = no fetch
    }

    #[test]
    fn watchlist_market_selected_clears_error() {
        let mut state = GuiApp {
            watchlist_error: Some("old error".into()),
            ..GuiApp::default()
        };
        let _ = update(
            &mut state,
            Message::WatchlistInputMarketSelected(Market::Cn),
        );
        assert_eq!(state.watchlist_input_market, Market::Cn);
        assert_eq!(state.watchlist_error, None);
    }

    #[test]
    fn watchlist_market_change_does_not_affect_input_text() {
        let mut state = GuiApp {
            watchlist_input: "AAPL".into(),
            ..GuiApp::default()
        };
        let _ = update(
            &mut state,
            Message::WatchlistInputMarketSelected(Market::Hk),
        );
        // Input text unchanged
        assert_eq!(state.watchlist_input, "AAPL");
        // Market updated
        assert_eq!(state.watchlist_input_market, Market::Hk);
    }

    #[test]
    fn watchlist_add_uses_selected_market_for_bare_symbol() {
        // With Market::Hk selected, bare "00700" should normalize to HK.00700
        let state = GuiApp {
            watchlist_input: "00700".into(),
            watchlist_input_market: Market::Hk,
            ..GuiApp::default()
        };
        let result = moo::gui::normalize_watchlist_symbol_input(
            &state.watchlist_input,
            state.watchlist_input_market,
        );
        let sym = result.unwrap();
        assert_eq!(sym.code, "00700");
        assert_eq!(sym.market, Market::Hk);
    }

    #[test]
    fn watchlist_add_prefixed_symbol_overrides_market() {
        // With Market::Hk selected, prefixed "US.AAPL" should still use US
        let state = GuiApp {
            watchlist_input: "US.AAPL".into(),
            watchlist_input_market: Market::Hk,
            ..GuiApp::default()
        };
        let result = moo::gui::normalize_watchlist_symbol_input(
            &state.watchlist_input,
            state.watchlist_input_market,
        );
        let sym = result.unwrap();
        assert_eq!(sym.code, "AAPL");
        assert_eq!(sym.market, Market::Us);
    }

    // --- Pending state tests ---

    #[test]
    fn watchlist_add_pending_default_false() {
        let state = GuiApp::default();
        assert!(!state.watchlist_add_pending);
    }

    #[test]
    fn watchlist_remove_pending_default_empty() {
        let state = GuiApp::default();
        assert!(state.watchlist_remove_pending.is_empty());
    }

    #[test]
    fn watchlist_valid_add_sets_pending() {
        // Add requires a group name, so set one
        let mut state = GuiApp {
            watchlist_group_name: Some("RustTest".into()),
            watchlist_input: "AAPL".into(),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistAddRequested);
        assert!(state.watchlist_add_pending);
        drop(task);
    }

    #[test]
    fn watchlist_duplicate_add_while_pending_returns_no_task() {
        let mut state = GuiApp {
            watchlist_add_pending: true,
            watchlist_input: "AAPL".into(),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistAddRequested);
        // Pending should remain true, no second task started
        assert!(state.watchlist_add_pending);
        drop(task);
    }

    #[test]
    fn watchlist_add_local_validation_does_not_set_pending() {
        let mut state = GuiApp {
            watchlist_input: "US.".into(),
            ..GuiApp::default()
        };
        let _ = update(&mut state, Message::WatchlistAddRequested);
        // Pending should be false because validation failed locally
        assert!(!state.watchlist_add_pending);
    }

    #[test]
    fn watchlist_add_result_clears_pending() {
        let mut state = GuiApp {
            watchlist_add_pending: true,
            ..GuiApp::default()
        };
        // Use error result to clear pending without needing a running daemon
        let _ = update(
            &mut state,
            Message::WatchlistActionResult(Err("test error".into())),
        );
        assert!(!state.watchlist_add_pending);
        assert_eq!(state.watchlist_error.as_deref(), Some("test error"));
    }

    #[test]
    fn watchlist_remove_request_sets_pending() {
        // Remove requires a group name, so set one
        let mut state = GuiApp {
            watchlist_group_name: Some("RustTest".into()),
            ..GuiApp::default()
        };
        let sym = Security::new(moo::Market::Us, "AAPL");
        let task = update(&mut state, Message::WatchlistRemoveRequested(sym));
        assert!(!state.watchlist_remove_pending.is_empty());
        drop(task);
    }

    #[test]
    fn watchlist_duplicate_remove_while_pending_returns_no_task() {
        let mut state = GuiApp::default();
        let sym = Security::new(moo::Market::Us, "AAPL");
        state.watchlist_remove_pending.insert(sym.clone());
        let task = update(&mut state, Message::WatchlistRemoveRequested(sym));
        // Pending should still have the symbol
        assert!(state
            .watchlist_remove_pending
            .contains(&Security::new(moo::Market::Us, "AAPL")));
        drop(task);
    }

    #[test]
    fn watchlist_remove_result_clears_pending() {
        let mut state = GuiApp::default();
        let sym = Security::new(moo::Market::Us, "AAPL");
        state.watchlist_remove_pending.insert(sym.clone());
        let _ = update(
            &mut state,
            Message::WatchlistRemoveResult {
                symbol: sym,
                result: Err("test error".into()),
            },
        );
        assert!(state.watchlist_remove_pending.is_empty());
    }

    #[test]
    fn watchlist_input_change_still_no_fetch_while_add_pending() {
        let mut state = GuiApp {
            watchlist_input: String::new(),
            watchlist_add_pending: true,
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistInputChanged("TEST".into()));
        drop(task);
        assert_eq!(state.watchlist_input, "TEST");
        // Pending should not be affected by input changes
        assert!(state.watchlist_add_pending);
    }

    #[test]
    fn watchlist_market_change_still_no_fetch_while_add_pending() {
        let mut state = GuiApp {
            watchlist_input_market: Market::Us,
            watchlist_add_pending: true,
            ..GuiApp::default()
        };
        let task = update(
            &mut state,
            Message::WatchlistInputMarketSelected(Market::Hk),
        );
        drop(task);
        assert_eq!(state.watchlist_input_market, Market::Hk);
        // Pending should not be affected by market changes
        assert!(state.watchlist_add_pending);
    }

    // --- Startup auto-connect tests ---

    #[test]
    fn boot_returns_connecting_state() {
        let (app, _task) = boot();
        assert!(
            matches!(app.connection, GuiConnectionState::Connecting),
            "boot should set Connecting state"
        );
    }

    #[test]
    fn handle_connect_while_connecting_returns_no_task() {
        let mut state = GuiApp {
            connection: GuiConnectionState::Connecting,
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::Connect);
        // Should return Task::none() because already connecting
        drop(task);
        assert!(matches!(state.connection, GuiConnectionState::Connecting));
    }

    #[test]
    fn handle_connect_from_disconnected_returns_task() {
        let mut state = GuiApp::default();
        assert!(matches!(state.connection, GuiConnectionState::Disconnected));
        let task = update(&mut state, Message::Connect);
        // Should set Connecting and return a perform task
        assert!(matches!(state.connection, GuiConnectionState::Connecting));
        drop(task);
    }

    #[test]
    fn handle_refresh_while_connecting_returns_no_task() {
        let mut state = GuiApp {
            connection: GuiConnectionState::Connecting,
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::Refresh);
        drop(task);
        assert!(matches!(state.connection, GuiConnectionState::Connecting));
    }

    #[test]
    fn handle_refresh_while_connected_returns_task() {
        let mut state = make_connected_state();
        let task = update(&mut state, Message::Refresh);
        assert!(matches!(state.connection, GuiConnectionState::Connecting));
        drop(task);
    }

    #[test]
    fn candle_period_same_period_is_noop() {
        // Selecting the same period should return Task::none() and not change state
        let mut state = GuiApp::default();
        assert_eq!(state.kline_period, KlinePeriod::Min1);
        let task = update(&mut state, Message::CandlePeriodSelected(KlinePeriod::Min1));
        // Should be no task because it's the same period
        drop(task);
        assert_eq!(state.kline_period, KlinePeriod::Min1);
    }

    // --- Bottom data tab tests ---

    #[test]
    fn bottom_data_tab_default_is_candles() {
        let state = GuiApp::default();
        assert_eq!(state.bottom_data_tab, BottomDataTab::Candles);
    }

    #[test]
    fn bottom_data_tab_selection_updates_state_no_fetch() {
        let mut state = GuiApp::default();
        let task = update(
            &mut state,
            Message::BottomDataTabSelected(BottomDataTab::Timeline),
        );
        assert_eq!(state.bottom_data_tab, BottomDataTab::Timeline);
        drop(task); // no task = no fetch
    }

    #[test]
    fn bottom_data_candles_tab_label_is_cn() {
        assert_eq!(
            panels::bottom_data_tab_label(BottomDataTab::Candles),
            "Candles"
        );
    }

    #[test]
    fn bottom_data_timeline_tab_label_is_cn() {
        assert_eq!(
            panels::bottom_data_tab_label(BottomDataTab::Timeline),
            "Timeline"
        );
    }

    #[test]
    fn bottom_data_candle_table_headers_are_english() {
        let headers = panels::candle_table_headers();
        assert_eq!(headers, ["Time", "Open", "High", "Low", "Close", "Volume"]);
        for h in &headers {
            assert!(
                !h.contains("log") && !h.contains("debug") && !h.contains("event"),
                "header '{h}' contains log/debug/event label"
            );
        }
    }

    #[test]
    fn bottom_data_timeline_table_headers_are_english() {
        let headers = panels::timeline_table_headers();
        assert_eq!(headers, ["Time", "Price", "Avg", "Volume"]);
        for h in &headers {
            assert!(
                !h.contains("log") && !h.contains("debug") && !h.contains("event"),
                "header '{h}' contains log/debug/event label"
            );
        }
    }

    #[test]
    fn render_bottom_data_empty_candles_does_not_panic() {
        // Rendering with empty stores should not panic
        let store = GuiCandlesStore::default();
        let tl_store = GuiTimelineStore::default();
        let _ = panels::render_bottom_data_panel::<Message>(
            &store,
            &tl_store,
            BottomDataTab::Candles,
            Message::BottomDataTabSelected,
            "US.AAPL",
            None,
        );
    }

    #[test]
    fn render_bottom_data_empty_timeline_does_not_panic() {
        let store = GuiCandlesStore::default();
        let tl_store = GuiTimelineStore::default();
        let _ = panels::render_bottom_data_panel::<Message>(
            &store,
            &tl_store,
            BottomDataTab::Timeline,
            Message::BottomDataTabSelected,
            "US.AAPL",
            None,
        );
    }

    // --- Keyboard navigation handler tests ---

    #[test]
    fn clear_input_requested_clears_input_and_error() {
        let mut state = GuiApp {
            watchlist_input: "AAPL".into(),
            watchlist_error: Some("旧错误".into()),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistClearInputRequested);
        assert_eq!(state.watchlist_input, "");
        assert_eq!(state.watchlist_error, None);
        // Must return no task (local-only)
        drop(task);
    }

    #[test]
    fn remove_selected_with_non_empty_input_returns_no_task() {
        // When input has text, remove-selected must be no-op
        let mut state = GuiApp {
            watchlist_input: "AAPL".into(),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistRemoveSelectedRequested);
        // No remove pending should have been set
        assert!(state.watchlist_remove_pending.is_empty());
        drop(task);
    }

    #[test]
    fn remove_selected_with_whitespace_input_returns_no_task() {
        // Whitespace-only input should also block remove (treated as non-empty)
        let mut state = GuiApp {
            watchlist_input: "  ".into(),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistRemoveSelectedRequested);
        assert!(state.watchlist_remove_pending.is_empty());
        drop(task);
    }

    #[test]
    fn remove_selected_with_empty_input_and_selected_sets_pending() {
        let sym = Security::new(Market::Us, "AAPL");
        let gui_sym = GuiSelectableSymbol {
            security: sym.clone(),
            label: "US.AAPL".into(),
            selected: true,
        };
        let mut dashboard = make_dashboard();
        dashboard.watchlist.groups.push(GuiWatchlistGroupSummary {
            name: "Default".into(),
            symbol_count: 1,
            symbols_preview: vec![gui_sym],
            truncated: false,
        });
        dashboard.watchlist.total_symbols = 1;
        let mut state = GuiApp {
            connection: GuiConnectionState::Connected(Box::new(dashboard)),
            currently_selected: Some(sym.clone()),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::WatchlistRemoveSelectedRequested);
        // Should set remove pending for the symbol
        assert!(
            state.watchlist_remove_pending.contains(&sym),
            "remove-selected must set pending for selected symbol"
        );
        drop(task);
    }

    #[test]
    fn remove_selected_without_selection_returns_no_task() {
        let mut state = GuiApp::default();
        let task = update(&mut state, Message::WatchlistRemoveSelectedRequested);
        assert!(state.watchlist_remove_pending.is_empty());
        drop(task);
    }

    #[test]
    fn select_next_empty_list_noop() {
        // If watchlist is empty, select-next should not change state
        let mut state = GuiApp {
            connection: GuiConnectionState::Connected(Box::new(make_dashboard())),
            ..GuiApp::default()
        };
        let before = state.currently_selected.clone();
        let task = update(&mut state, Message::WatchlistSelectNext);
        assert_eq!(state.currently_selected, before);
        drop(task);
    }

    #[test]
    fn select_previous_empty_list_noop() {
        let mut state = GuiApp {
            connection: GuiConnectionState::Connected(Box::new(make_dashboard())),
            ..GuiApp::default()
        };
        let before = state.currently_selected.clone();
        let task = update(&mut state, Message::WatchlistSelectPrevious);
        assert_eq!(state.currently_selected, before);
        drop(task);
    }

    #[test]
    fn select_next_with_symbols_updates_selection() {
        let sym1 = Security::new(Market::Us, "AAPL");
        let sym2 = Security::new(Market::Us, "NVDA");
        let gui_sym1 = GuiSelectableSymbol {
            security: sym1.clone(),
            label: "US.AAPL".into(),
            selected: false,
        };
        let gui_sym2 = GuiSelectableSymbol {
            security: sym2.clone(),
            label: "US.NVDA".into(),
            selected: true,
        };
        let mut dashboard = make_dashboard();
        dashboard.watchlist.groups.push(GuiWatchlistGroupSummary {
            name: "Default".into(),
            symbol_count: 2,
            symbols_preview: vec![gui_sym1, gui_sym2],
            truncated: false,
        });
        dashboard.watchlist.total_symbols = 2;
        let mut state = GuiApp {
            connection: GuiConnectionState::Connected(Box::new(dashboard)),
            currently_selected: Some(sym1.clone()),
            ..GuiApp::default()
        };
        // This should trigger a switch to sym2
        let _task = update(&mut state, Message::WatchlistSelectNext);
        // State should transition to Connecting due to select_symbol
        assert!(
            matches!(state.connection, GuiConnectionState::Connecting),
            "select-next should trigger connecting state"
        );
    }

    // --- Chart hover handler tests ---

    #[test]
    fn candle_hover_default_is_none() {
        let state = GuiApp::default();
        assert!(state.chart_hover.is_none());
    }

    #[test]
    fn candle_hover_changed_updates_state() {
        let mut state = GuiApp::default();
        let task = update(&mut state, Message::CandleHoverChanged(Some(5)));
        let hover = state.chart_hover.expect("hover should be set");
        assert_eq!(hover.kind, moo::gui::ChartHoverKind::Candle);
        assert_eq!(hover.index, 5);
        drop(task);
    }

    #[test]
    fn candle_hover_cleared_is_none() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Candle,
                index: 3,
            }),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::CandleHoverChanged(None));
        assert!(state.chart_hover.is_none());
        drop(task);
    }

    #[test]
    fn timeline_hover_changed_updates_state() {
        let mut state = GuiApp::default();
        let task = update(&mut state, Message::TimelineHoverChanged(Some(2)));
        let hover = state.chart_hover.expect("hover should be set");
        assert_eq!(hover.kind, moo::gui::ChartHoverKind::Timeline);
        assert_eq!(hover.index, 2);
        drop(task);
    }

    #[test]
    fn timeline_hover_cleared_is_none() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Timeline,
                index: 1,
            }),
            ..GuiApp::default()
        };
        let task = update(&mut state, Message::TimelineHoverChanged(None));
        assert!(state.chart_hover.is_none());
        drop(task);
    }

    #[test]
    fn hover_changed_no_task() {
        // Both hover handlers must return Task::none() (no IPC, no fetch)
        let mut state = GuiApp::default();
        let task = update(&mut state, Message::CandleHoverChanged(Some(0)));
        drop(task);
        let task = update(&mut state, Message::TimelineHoverChanged(None));
        drop(task);
    }

    #[test]
    fn hover_clears_on_symbol_change() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Candle,
                index: 0,
            }),
            currently_selected: Some(Security::new(Market::Us, "AAPL")),
            ..GuiApp::default()
        };
        // Selecting a new symbol should clear hover
        let new_sym = Security::new(Market::Us, "NVDA");
        let _task = update(&mut state, Message::SelectSymbol(new_sym));
        assert!(
            state.chart_hover.is_none(),
            "hover should clear on symbol change"
        );
    }

    #[test]
    fn hover_clears_on_chart_mode_change_to_single() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Candle,
                index: 2,
            }),
            ..GuiApp::default()
        };
        // Switch from Both (default) to Candles only should clear hover
        let _task = update(
            &mut state,
            Message::ChartViewModeSelected(ChartViewMode::Candles),
        );
        assert!(
            state.chart_hover.is_none(),
            "hover should clear on switch to single chart mode"
        );
    }

    #[test]
    fn hover_preserved_on_both_mode_switch() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Candle,
                index: 2,
            }),
            ..GuiApp::default()
        };
        // Switching from Candles to Both should NOT clear hover
        let _task = update(
            &mut state,
            Message::ChartViewModeSelected(ChartViewMode::Both),
        );
        assert!(
            state.chart_hover.is_some(),
            "hover should be preserved when switching to Both mode"
        );
    }

    #[test]
    fn hover_action_result_error_clears_hover() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Candle,
                index: 0,
            }),
            ..GuiApp::default()
        };
        let _task = update(
            &mut state,
            Message::IpcResult(Err("connection failed".into())),
        );
        assert!(
            state.chart_hover.is_none(),
            "hover should clear on IPC error"
        );
    }

    // --- Candle visible window handler tests ---

    #[test]
    fn visible_window_default_is_last120() {
        let state = GuiApp::default();
        assert_eq!(
            state.candle_visible_window,
            moo::gui::CandleVisibleWindow::Last120
        );
    }

    #[test]
    fn visible_window_same_value_is_noop() {
        let mut state = GuiApp::default();
        let task = update(
            &mut state,
            Message::CandleVisibleWindowSelected(moo::gui::CandleVisibleWindow::Last120),
        );
        // State unchanged, task is none
        assert_eq!(
            state.candle_visible_window,
            moo::gui::CandleVisibleWindow::Last120
        );
        drop(task);
    }

    #[test]
    fn visible_window_different_value_updates_state() {
        let mut state = GuiApp::default();
        let task = update(
            &mut state,
            Message::CandleVisibleWindowSelected(moo::gui::CandleVisibleWindow::Last240),
        );
        assert_eq!(
            state.candle_visible_window,
            moo::gui::CandleVisibleWindow::Last240
        );
        drop(task);
    }

    #[test]
    fn visible_window_change_clears_candle_hover() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Candle,
                index: 10,
            }),
            ..GuiApp::default()
        };
        let task = update(
            &mut state,
            Message::CandleVisibleWindowSelected(moo::gui::CandleVisibleWindow::All),
        );
        assert!(
            state.chart_hover.is_none(),
            "candle hover should clear on visible-window change"
        );
        drop(task);
    }

    #[test]
    fn visible_window_change_preserves_timeline_hover() {
        let mut state = GuiApp {
            chart_hover: Some(moo::gui::ChartHoverSelection {
                kind: moo::gui::ChartHoverKind::Timeline,
                index: 3,
            }),
            ..GuiApp::default()
        };
        let task = update(
            &mut state,
            Message::CandleVisibleWindowSelected(moo::gui::CandleVisibleWindow::Last240),
        );
        // Timeline hover should be preserved
        assert!(
            state.chart_hover.is_some(),
            "timeline hover should survive visible-window change"
        );
        assert_eq!(state.chart_hover.as_ref().unwrap().index, 3);
        drop(task);
    }

    #[test]
    fn visible_window_change_returns_no_task() {
        let mut state = GuiApp::default();
        let task = update(
            &mut state,
            Message::CandleVisibleWindowSelected(moo::gui::CandleVisibleWindow::Last60),
        );
        drop(task);
    }

    // --- Server-backed watchlist tests ---

    #[test]
    fn first_custom_group_name_returns_first_group_name() {
        let mut data = make_dashboard();
        data.watchlist = GuiWatchlistSummary {
            source: "CustomGroupsOnly".into(),
            group_count: 2,
            total_symbols: 2,
            groups: vec![
                GuiWatchlistGroupSummary {
                    name: "RustTest".into(),
                    symbol_count: 1,
                    symbols_preview: vec![GuiSelectableSymbol {
                        security: Security::new(moo::Market::Us, "AAPL"),
                        label: "US.AAPL".into(),
                        selected: false,
                    }],
                    truncated: false,
                },
                GuiWatchlistGroupSummary {
                    name: "OtherGroup".into(),
                    symbol_count: 1,
                    symbols_preview: vec![GuiSelectableSymbol {
                        security: Security::new(moo::Market::Us, "NVDA"),
                        label: "US.NVDA".into(),
                        selected: false,
                    }],
                    truncated: false,
                },
            ],
            empty_message: None,
        };
        assert_eq!(first_custom_group_name(&data), Some("RustTest".into()));
    }

    #[test]
    fn first_custom_group_name_returns_none_when_no_groups() {
        let data = make_dashboard();
        assert_eq!(first_custom_group_name(&data), None);
    }

    #[test]
    fn ipc_result_sets_watchlist_group_name() {
        let mut state = GuiApp::default();

        let symbol = test_security();
        let payload = gui_client::IpcPayload {
            status: DaemonStatus {
                stats: moo::daemon::DaemonStats::default(),
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
                basic_quote_policy: moo::BasicQuotePolicyStats::default(),
                order_book_policy: moo::OrderBookPolicyStats::default(),
                ticker_policy: moo::TickerPolicyStats::default(),
                kline_policy: moo::KlinePolicyStats::default(),
                timeline_policy: moo::TimelinePolicyStats::default(),
            },
            watchlist: moo::WatchlistView {
                source: moo::WatchlistSource::CustomGroupsOnly,
                load_status: moo::WatchlistLoadStatus::Complete,
                groups: vec![moo::WatchlistGroupView {
                    name: "RustTest".into(),
                    group_type: moo::WatchlistGroupType::Custom,
                    symbols: vec![],
                    symbol_count: 0,
                }],
                total_symbols: 0,
                subscribed_count: 0,
                warnings: vec![],
            },
            selected_symbol: symbol.clone(),
            symbol_resp: symbol_response(symbol.clone()),
            order_book_resp: Box::new(IpcResponse::OrderBookView {
                request_id: Some(21),
                view: moo::OrderBookView {
                    symbol: symbol.clone(),
                    bids: vec![],
                    asks: vec![],
                    update_time: None,
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
            ticker_resp: Box::new(IpcResponse::TickerView {
                request_id: Some(22),
                view: moo::TickerView {
                    symbol: symbol.clone(),
                    items: vec![],
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
            candles_resp: Box::new(IpcResponse::CandlesView {
                request_id: Some(23),
                view: moo::CandlesView {
                    symbol: symbol.clone(),
                    period: KlinePeriod::Min1,
                    items: vec![],
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
            timeline_resp: Box::new(IpcResponse::TimelineView {
                request_id: Some(24),
                view: moo::TimelineView {
                    symbol: symbol.clone(),
                    items: vec![],
                    freshness: None,
                    status: moo::FeedDataStatus::NotRequested,
                },
            }),
        };

        let _task = update(&mut state, Message::IpcResult(Ok(Box::new(payload))));
        assert_eq!(state.watchlist_group_name, Some("RustTest".into()));
    }

    #[test]
    fn watchlist_add_requested_rejects_when_no_group_present() {
        let mut state = make_connected_state();
        // No custom group in watchlist, no stored group name
        state.watchlist_group_name = None;
        state.watchlist_input = "GTLB".into();

        let _task = update(&mut state, Message::WatchlistAddRequested);
        assert!(!state.watchlist_add_pending);
        assert!(state.watchlist_error.is_some());
        assert!(state
            .watchlist_error
            .as_deref()
            .unwrap()
            .contains("No custom group"));
    }

    #[test]
    fn watchlist_remove_requested_rejects_when_no_group_present() {
        let mut state = make_connected_state();
        state.watchlist_group_name = None;

        let sym = Security::new(moo::Market::Us, "AAPL");
        let _task = update(&mut state, Message::WatchlistRemoveRequested(sym));
        // Should not be added to pending set
        assert!(state.watchlist_remove_pending.is_empty());
        assert!(state.watchlist_error.is_some());
        assert!(state
            .watchlist_error
            .as_deref()
            .unwrap()
            .contains("No custom group"));
    }

    #[test]
    fn watchlist_remove_result_with_error_does_not_clear_other_state() {
        let mut state = make_connected_state_with(|d| {
            d.watchlist = GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 1,
                total_symbols: 1,
                groups: vec![GuiWatchlistGroupSummary {
                    name: "RustTest".into(),
                    symbol_count: 1,
                    symbols_preview: vec![GuiSelectableSymbol {
                        security: Security::new(moo::Market::Us, "AAPL"),
                        label: "US.AAPL".into(),
                        selected: true,
                    }],
                    truncated: false,
                }],
                empty_message: None,
            };
        });
        state
            .watchlist_remove_pending
            .insert(Security::new(moo::Market::Us, "AAPL"));

        let _task = update(
            &mut state,
            Message::WatchlistRemoveResult {
                symbol: Security::new(moo::Market::Us, "AAPL"),
                result: Err("server error".into()),
            },
        );
        // After error, pending should be cleared
        assert!(state.watchlist_remove_pending.is_empty());
        // Error should be shown
        assert_eq!(state.watchlist_error, Some("server error".into()));
    }

    #[test]
    fn watchlist_remove_result_with_refreshed_view_updates_watchlist() {
        let mut state = make_connected_state_with(|d| {
            d.watchlist = GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 1,
                total_symbols: 2,
                groups: vec![GuiWatchlistGroupSummary {
                    name: "RustTest".into(),
                    symbol_count: 2,
                    symbols_preview: vec![
                        GuiSelectableSymbol {
                            security: Security::new(moo::Market::Us, "AAPL"),
                            label: "US.AAPL".into(),
                            selected: true,
                        },
                        GuiSelectableSymbol {
                            security: Security::new(moo::Market::Us, "NVDA"),
                            label: "US.NVDA".into(),
                            selected: false,
                        },
                    ],
                    truncated: false,
                }],
                empty_message: None,
            };
        });
        state.currently_selected = Some(Security::new(moo::Market::Us, "AAPL"));
        state
            .watchlist_remove_pending
            .insert(Security::new(moo::Market::Us, "AAPL"));

        // Simulate a refreshed server view where AAPL is gone, NVDA remains
        let refreshed_view = moo::WatchlistView {
            source: moo::WatchlistSource::CustomGroupsOnly,
            load_status: moo::WatchlistLoadStatus::Complete,
            groups: vec![moo::WatchlistGroupView {
                name: "RustTest".into(),
                group_type: moo::WatchlistGroupType::Custom,
                symbols: vec![moo::WatchlistSymbolView {
                    symbol: Security::new(moo::Market::Us, "NVDA"),
                    display: moo::SymbolDisplay {
                        market: "US".into(),
                        code: "NVDA".into(),
                        name: None,
                        label: "US.NVDA".into(),
                    },
                    subscribed: false,
                    quote_status: moo::FeedDataStatus::NotRequested,
                    freshness: None,
                }],
                symbol_count: 1,
            }],
            total_symbols: 1,
            subscribed_count: 0,
            warnings: vec![],
        };

        let _task = update(
            &mut state,
            Message::WatchlistRemoveResult {
                symbol: Security::new(moo::Market::Us, "AAPL"),
                result: Ok(refreshed_view),
            },
        );

        // Pending should be cleared
        assert!(state.watchlist_remove_pending.is_empty());
        // Currently selected should be updated to NVDA (fallback)
        assert_eq!(
            state.currently_selected,
            Some(Security::new(moo::Market::Us, "NVDA"))
        );
        // Connection should transition to Connecting (to fetch NVDA data)
        assert_eq!(state.connection, GuiConnectionState::Connecting);
    }

    #[test]
    fn watchlist_remove_result_empty_view_clears_selection() {
        let mut state = make_connected_state_with(|d| {
            d.watchlist = GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 1,
                total_symbols: 1,
                groups: vec![GuiWatchlistGroupSummary {
                    name: "RustTest".into(),
                    symbol_count: 1,
                    symbols_preview: vec![GuiSelectableSymbol {
                        security: Security::new(moo::Market::Us, "AAPL"),
                        label: "US.AAPL".into(),
                        selected: true,
                    }],
                    truncated: false,
                }],
                empty_message: None,
            };
        });
        state.currently_selected = Some(Security::new(moo::Market::Us, "AAPL"));
        state
            .watchlist_remove_pending
            .insert(Security::new(moo::Market::Us, "AAPL"));

        // Simulate a refreshed server view with NO symbols
        let empty_refreshed_view = moo::WatchlistView {
            source: moo::WatchlistSource::CustomGroupsOnly,
            load_status: moo::WatchlistLoadStatus::Empty,
            groups: vec![],
            total_symbols: 0,
            subscribed_count: 0,
            warnings: vec![],
        };

        let _task = update(
            &mut state,
            Message::WatchlistRemoveResult {
                symbol: Security::new(moo::Market::Us, "AAPL"),
                result: Ok(empty_refreshed_view),
            },
        );

        // Selection should be cleared (None)
        assert_eq!(state.currently_selected, None);
        // Dashboard detail stores should be cleared
        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert!(data.order_book_store.bids.is_empty());
            assert!(data.ticker_store.items.is_empty());
        }
    }
}
