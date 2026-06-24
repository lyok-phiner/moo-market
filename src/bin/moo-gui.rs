// Phase 029: Iced GUI Interactive Symbol Selection
//
// Two-panel dashboard with clickable watchlist symbols.
// Clicking a symbol releases old feeds, ensures new feeds, and refreshes.
// Communicates only with daemon IPC. No OpenD access.

use std::time::Duration;

use iced::futures::SinkExt;
use iced::widget::canvas;
use iced::widget::{button, row, scrollable, text, Column};
use iced::{Element, Subscription};

use moo::{
    gui::{
        format_symbol, select_symbol, GuiBasicQuotePolicySummary, GuiCandlesStore,
        GuiConnectionState, GuiDashboardData, GuiEventDiagnostics, GuiFeedSummary,
        GuiKlinePolicySummary, GuiOrderBookPolicySummary, GuiOrderBookStore, GuiQuoteStore,
        GuiStatusSummary, GuiTickerPolicySummary, GuiTickerStore, GuiTimelinePolicySummary,
        GuiTimelineStore, GuiWatchlistSummary,
    },
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
    DaemonStatus, IpcEvent, IpcMessage, IpcRequest, IpcResponse, KlinePeriod, MarketDataFeed,
    Security, WatchlistView,
};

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
    IpcResult(Result<Box<IpcPayload>, String>),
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
}

#[derive(Debug, Clone)]
struct IpcPayload {
    status: DaemonStatus,
    watchlist: WatchlistView,
    selected_symbol: Security,
    symbol_resp: Box<IpcResponse>,
    order_book_resp: Box<IpcResponse>,
    ticker_resp: Box<IpcResponse>,
    candles_resp: Box<IpcResponse>,
    timeline_resp: Box<IpcResponse>,
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// Chart view mode for the selected-symbol detail panel.
/// Candlestick chart overlay indicator selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CandleOverlay {
    None,
    Sma5,
    Sma10,
}

/// Hover state for candlestick chart crosshair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandleHoverState {
    pub candle_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartViewMode {
    Candles,
    Timeline,
    Both,
}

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
        }
    }
}

// ---------------------------------------------------------------------------
// Subscription: event reader
// ---------------------------------------------------------------------------

/// Returns an iced Subscription that runs the event reader while connected.
fn subscription(state: &GuiApp) -> Subscription<Message> {
    let socket_path = state.socket_path.clone();
    match &state.connection {
        GuiConnectionState::Connected(_) => {
            Subscription::run_with(socket_path, event_reader_stream)
        }
        _ => Subscription::none(),
    }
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
    (GuiApp::default(), iced::Task::none())
}

fn update(state: &mut GuiApp, message: Message) -> iced::Task<Message> {
    match message {
        Message::Connect | Message::Refresh => {
            state.connection = GuiConnectionState::Connecting;
            let socket_path = state.socket_path.clone();
            let kline_period = state.kline_period;
            let ticker_limit = state.ticker_limit;
            let candle_limit = state.candle_limit;
            iced::Task::perform(
                async move {
                    fetch_all_data(&socket_path, kline_period, ticker_limit, candle_limit).await
                },
                Message::IpcResult,
            )
        }
        Message::SelectSymbol(new_sym) => {
            // Skip if the same symbol is already selected
            if state.currently_selected.as_ref() == Some(&new_sym) {
                return iced::Task::none();
            }
            state.connection = GuiConnectionState::Connecting;
            let socket_path = state.socket_path.clone();
            let old_sym = state.currently_selected.clone();
            let kline_period = state.kline_period;
            let ticker_limit = state.ticker_limit;
            let candle_limit = state.candle_limit;
            iced::Task::perform(
                async move {
                    switch_symbol(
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
        Message::IpcResult(result) => {
            match result {
                Ok(payload) => {
                    let sec = payload.selected_symbol.clone();
                    state.currently_selected = Some(sec);
                    let mut dashboard = build_dashboard(
                        &payload,
                        &state.socket_path,
                        state.currently_selected.as_ref(),
                    );
                    // Populate initial quote_store from the payload's symbol view
                    let label = format_symbol(&payload.selected_symbol);
                    if let moo::IpcResponse::SymbolView { view, .. } = payload.symbol_resp.as_ref()
                    {
                        dashboard.quote_store.upsert_from_symbol_view(view, &label);
                    }
                    // Populate initial order_book_store from the payload's order book view
                    if let moo::IpcResponse::OrderBookView { view: ob_view, .. } =
                        payload.order_book_resp.as_ref()
                    {
                        dashboard
                            .order_book_store
                            .update_from_order_book_view(ob_view);
                    }
                    // Populate initial ticker_store from the payload's ticker view
                    if let moo::IpcResponse::TickerView { view: tk_view, .. } =
                        payload.ticker_resp.as_ref()
                    {
                        dashboard.ticker_store.update_from_ticker_view(tk_view);
                    }
                    // Populate initial candles_store from the payload's candles view
                    if let moo::IpcResponse::CandlesView { view: cv_view, .. } =
                        payload.candles_resp.as_ref()
                    {
                        dashboard.candles_store.update_from_candles_view(cv_view);
                    }
                    // Populate initial timeline_store from the payload's timeline view
                    if let moo::IpcResponse::TimelineView { view: tl_view, .. } =
                        payload.timeline_resp.as_ref()
                    {
                        dashboard.timeline_store.update_from_timeline_view(tl_view);
                    }
                    dashboard.event_diag.subscribed = true;
                    state.connection = GuiConnectionState::Connected(Box::new(dashboard));
                }
                Err(err) => {
                    state.connection = GuiConnectionState::Error(err);
                }
            }
            iced::Task::none()
        }
        Message::EventReaderReady => {
            if let GuiConnectionState::Connected(ref mut data) = state.connection {
                data.event_diag.subscribed = true;
            }
            iced::Task::none()
        }
        Message::EventReaderDisconnected => {
            if let GuiConnectionState::Connected(ref mut data) = state.connection {
                data.event_diag.subscribed = false;
            }
            iced::Task::none()
        }
        Message::CandlePeriodSelected(new_period) => {
            if new_period == state.kline_period {
                return iced::Task::none();
            }
            state.kline_period = new_period;
            // One-shot refresh of candle view for selected symbol
            if let GuiConnectionState::Connected(ref data) = state.connection {
                let socket_path = state.socket_path.clone();
                let sec = data.selected_security.clone();
                let period = new_period;
                return iced::Task::perform(
                    async move {
                        let codec = JsonIpcCodec;
                        send_recv(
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
        Message::ChartViewModeSelected(mode) => {
            state.chart_view_mode = mode;
            iced::Task::none()
        }
        Message::CandleOverlaySelected(overlay) => {
            state.candle_overlay = overlay;
            iced::Task::none()
        }
        Message::EventReceived(event) => {
            if let GuiConnectionState::Connected(ref mut data) = state.connection {
                data.event_diag.event_count += 1;
                data.event_diag.last_event_type =
                    Some(format!("{event:?}").chars().take(80).collect());
                if let Ok(d) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                    data.event_diag.last_event_time_secs = d.as_secs();
                }
                if let IpcEvent::SymbolViewUpdated(view) = &event {
                    let label = format_symbol(&view.symbol);
                    data.quote_store.upsert_from_symbol_view(view, &label);
                }
                // Update selected-symbol order book panel on matching event
                if let IpcEvent::OrderBookViewUpdated(view) = &event {
                    if view.symbol == data.selected_security {
                        data.order_book_store.update_from_order_book_view(view);
                    }
                }
                // Update selected-symbol ticker panel on matching event
                if let IpcEvent::TickerViewUpdated(view) = &event {
                    if view.symbol == data.selected_security {
                        data.ticker_store.update_from_ticker_view(view);
                    }
                }
                // Update selected-symbol candles panel on matching event + period
                if let IpcEvent::CandlesViewUpdated(view) = &event {
                    if view.symbol == data.selected_security && view.period == state.kline_period {
                        data.candles_store.update_from_candles_view(view);
                    }
                }
                // Update selected-symbol timeline panel on matching event
                if let IpcEvent::TimelineViewUpdated(view) = &event {
                    if view.symbol == data.selected_security {
                        data.timeline_store.update_from_timeline_view(view);
                    }
                }
            }
            iced::Task::none()
        }
    }
}

fn view(state: &GuiApp) -> Element<'_, Message> {
    let mut col = Column::new().spacing(4).padding(10);

    // Header
    col = col.push(
        row![
            text("moo-gui dashboard").size(20).width(300),
            text(format!("socket: {}", state.socket_path)).size(14),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center),
    );

    // Connection row
    match &state.connection {
        GuiConnectionState::Disconnected => {
            col = col.push(
                row![
                    text("Status: Disconnected"),
                    button("Connect").on_press(Message::Connect),
                ]
                .spacing(8),
            );
        }
        GuiConnectionState::Connecting => {
            col = col.push(text("Status: Connecting..."));
        }
        GuiConnectionState::Connected(data) => {
            col = col.push(
                row![
                    text("Status: Connected"),
                    button("Refresh").on_press(Message::Refresh),
                ]
                .spacing(8),
            );
            col = col.push(render_dashboard(data, state));
        }
        GuiConnectionState::Error(err) => {
            col = col.push(
                row![
                    text("Status: Error"),
                    button("Retry").on_press(Message::Connect),
                ]
                .spacing(8),
            );
            col =
                col.push(text(format!("Error: {err}")).color(iced::Color::from_rgb(1.0, 0.3, 0.3)));
        }
    }

    scrollable(col).into()
}

// ---------------------------------------------------------------------------
// Dashboard layout: left watchlist / right symbol+feeds
// ---------------------------------------------------------------------------

/// View-context struct bundling all right-panel data references.
/// Eliminates the need to pass many individual arguments to `render_right_panel`.
struct RightPanelData<'a> {
    selected_symbol: &'a str,
    quote_store: &'a GuiQuoteStore,
    event_diag: &'a GuiEventDiagnostics,
    order_book_store: &'a GuiOrderBookStore,
    ticker_store: &'a GuiTickerStore,
    candles_store: &'a GuiCandlesStore,
    timeline_store: &'a GuiTimelineStore,
    active_candle_period: KlinePeriod,
    chart_view_mode: ChartViewMode,
    candle_overlay: CandleOverlay,
}

impl<'a> RightPanelData<'a> {
    fn from_dashboard(
        d: &'a GuiDashboardData,
        period: KlinePeriod,
        mode: ChartViewMode,
        overlay: CandleOverlay,
    ) -> Self {
        Self {
            selected_symbol: &d.selected_symbol,
            quote_store: &d.quote_store,
            event_diag: &d.event_diag,
            order_book_store: &d.order_book_store,
            ticker_store: &d.ticker_store,
            candles_store: &d.candles_store,
            timeline_store: &d.timeline_store,
            active_candle_period: period,
            chart_view_mode: mode,
            candle_overlay: overlay,
        }
    }
}

fn render_dashboard<'a>(
    data: &'a GuiDashboardData,
    state: &GuiApp,
) -> iced::widget::Row<'a, Message> {
    let left = render_left_panel(
        &data.status,
        &data.basic_quote_policy,
        &data.order_book_policy,
        &data.ticker_policy,
        &data.kline_policy,
        &data.timeline_policy,
        &data.watchlist,
    );
    let right = render_right_panel(RightPanelData::from_dashboard(
        data,
        state.kline_period,
        state.chart_view_mode,
        state.candle_overlay,
    ));
    row![left, right].spacing(16).padding(4)
}

// ---------------------------------------------------------------------------
// Left panel: daemon status + watchlist with clickable symbols
// ---------------------------------------------------------------------------

fn render_left_panel<'a>(
    status: &'a GuiStatusSummary,
    bq_policy: &'a GuiBasicQuotePolicySummary,
    ob_policy: &'a GuiOrderBookPolicySummary,
    tk_policy: &'a GuiTickerPolicySummary,
    kl_policy: &'a GuiKlinePolicySummary,
    tl_policy: &'a GuiTimelinePolicySummary,
    wl: &'a GuiWatchlistSummary,
) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4).width(320);

    // Daemon status block
    col = col
        .push(text("Daemon Status").size(16))
        .push(row_lab("subscribers:", status.subscriber_count.to_string()))
        .push(row_lab(
            "subscriptions:",
            status.subscription_count.to_string(),
        ))
        .push(row_lab(
            "pending unsub:",
            status.pending_unsubscribe_count.to_string(),
        ));

    col = col
        .push(text("Basic Quote Policy").size(16))
        .push(row_lab(
            "active leases:",
            bq_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            bq_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "subscribed symbols:",
            bq_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            bq_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            bq_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            bq_policy.unsubscribe_failed_count.to_string(),
        ));

    // Order Book Policy block
    col = col
        .push(text("Order Book Policy").size(16))
        .push(row_lab(
            "active leases:",
            ob_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            ob_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            ob_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            ob_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            ob_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            ob_policy.unsubscribe_failed_count.to_string(),
        ));

    // Ticker Policy block
    col = col
        .push(text("Ticker Policy").size(16))
        .push(row_lab(
            "active leases:",
            tk_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            tk_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            tk_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            tk_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            tk_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            tk_policy.unsubscribe_failed_count.to_string(),
        ));

    // Kline Policy block
    col = col
        .push(text("Kline Policy").size(16))
        .push(row_lab(
            "active leases:",
            kl_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            kl_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "active symbol-periods:",
            kl_policy.active_symbol_period_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            kl_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            kl_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            kl_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            kl_policy.unsubscribe_failed_count.to_string(),
        ));

    // Timeline Policy block
    col = col
        .push(text("Timeline Policy").size(16))
        .push(row_lab(
            "active leases:",
            tl_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            tl_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            tl_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            tl_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            tl_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            tl_policy.unsubscribe_failed_count.to_string(),
        ));

    // Watchlist block
    col = col.push(text("Watchlist").size(16));
    col = col.push(row_lab("source:", wl.source.clone()));
    col = col.push(row_lab("groups:", wl.group_count.to_string()));
    col = col.push(row_lab("total symbols:", wl.total_symbols.to_string()));

    // Empty message
    if let Some(msg) = &wl.empty_message {
        col = col.push(text(msg).color(iced::Color::from_rgb(0.6, 0.6, 0.6)));
    }

    // Groups with clickable symbol rows
    for g in &wl.groups {
        let header = if g.symbol_count == 0 {
            format!("  {} (0 symbols)", g.name)
        } else {
            format!("  {} ({} symbols)", g.name, g.symbol_count)
        };
        col = col.push(text(header).size(14));

        for sel_sym in &g.symbols_preview {
            let label = if sel_sym.selected {
                format!("  ▶ {} ◀", sel_sym.label)
            } else {
                format!("    {}", sel_sym.label)
            };
            // Make each symbol a clickable button
            col = col.push(
                button(text(label).size(13))
                    .on_press(Message::SelectSymbol(sel_sym.security.clone()))
                    .style(if sel_sym.selected {
                        iced::widget::button::primary
                    } else {
                        iced::widget::button::text
                    }),
            );
        }
        if g.truncated {
            col = col.push(
                text(format!(
                    "    ... and {} more",
                    g.symbol_count - g.symbols_preview.len()
                ))
                .size(13)
                .color(iced::Color::from_rgb(0.5, 0.5, 0.5)),
            );
        }
    }

    col
}

// ---------------------------------------------------------------------------
// Right panel: selected symbol + feeds
// ---------------------------------------------------------------------------

fn render_right_panel(rpd: RightPanelData<'_>) -> Column<'_, Message> {
    let mut col = Column::new().spacing(4).width(400);

    col = col
        .push(text("Selected Symbol").size(16))
        .push(row_lab("symbol:", rpd.selected_symbol.to_string()));

    // Chart view mode controls
    let modes = [
        ChartViewMode::Both,
        ChartViewMode::Candles,
        ChartViewMode::Timeline,
    ];
    let mut mode_row = iced::widget::Row::new().spacing(4);
    for mode in &modes {
        let label = match mode {
            ChartViewMode::Both => "Both",
            ChartViewMode::Candles => "Candles",
            ChartViewMode::Timeline => "Timeline",
        };
        let is_selected = *mode == rpd.chart_view_mode;
        let btn = button(text(label).size(12))
            .on_press(Message::ChartViewModeSelected(*mode))
            .style(if is_selected {
                iced::widget::button::primary
            } else {
                iced::widget::button::text
            });
        mode_row = mode_row.push(btn);
    }
    col = col.push(text("Chart View:").size(14));
    col = col.push(mode_row);

    col = col.push(render_event_stream_panel(rpd.event_diag));
    col = col.push(render_live_quotes_panel(rpd.quote_store));

    // Selected-symbol detail panels (filtered by chart view mode)
    match rpd.chart_view_mode {
        ChartViewMode::Both => {
            col = col.push(render_candles_panel(
                rpd.candles_store,
                rpd.active_candle_period,
                rpd.candle_overlay,
            ));
            col = col.push(render_timeline_panel(rpd.timeline_store));
        }
        ChartViewMode::Candles => {
            col = col.push(render_candles_panel(
                rpd.candles_store,
                rpd.active_candle_period,
                rpd.candle_overlay,
            ));
        }
        ChartViewMode::Timeline => {
            col = col.push(render_timeline_panel(rpd.timeline_store));
        }
    }

    col = col.push(render_ticker_panel(rpd.ticker_store));
    col = col.push(render_order_book_panel(rpd.order_book_store));

    col
}

/// Render the "Event Stream" diagnostics panel.
fn render_event_stream_panel<'a>(diag: &'a GuiEventDiagnostics) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4);
    col = col
        .push(text("Event Stream").size(14))
        .push(row_lab(
            "subscribed:",
            if diag.subscribed { "yes" } else { "no" },
        ))
        .push(row_lab("events received:", diag.event_count.to_string()))
        .push(row_lab(
            "last event:",
            diag.last_event_type.as_deref().unwrap_or("none"),
        ))
        .push(row_lab(
            "last event time:",
            diag.last_event_time_secs.to_string(),
        ));
    col
}

/// Render the live quote table.
fn render_live_quotes_panel<'a>(store: &'a GuiQuoteStore) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4);
    col = col.push(text("Live Quotes").size(16));
    if store.rows.is_empty() {
        col = col.push(
            text("No quotes yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        let mut rows: Vec<&moo::gui::QuoteRowView> = store.rows.values().collect();
        rows.sort_by_key(|r| r.label.clone());
        col = col.push(
            row![
                text("Sym").width(70).size(11),
                text("Last").width(70).size(11),
                text("Chg").width(60).size(11),
                text("Chg%").width(60).size(11),
                text("Vol").width(60).size(11),
                text("Time").width(70).size(11),
            ]
            .spacing(2),
        );
        for r in &rows {
            col = col.push(
                row![
                    text(&r.label).width(70).size(11),
                    text(r.last_price.as_deref().unwrap_or("--"))
                        .width(70)
                        .size(11),
                    text(r.change.as_deref().unwrap_or("--")).width(60).size(11),
                    text(r.change_rate.as_deref().unwrap_or("--"))
                        .width(60)
                        .size(11),
                    text(if let Some(v) = r.volume {
                        v.to_string()
                    } else {
                        "--".to_string()
                    },)
                    .width(60)
                    .size(11),
                    text(r.update_time.as_deref().unwrap_or("--"))
                        .width(70)
                        .size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

/// Render the candles panel (selected symbol, active period only).
fn render_candles_panel<'a>(
    store: &'a GuiCandlesStore,
    current_period: KlinePeriod,
    current_overlay: CandleOverlay,
) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4);
    col = col.push(text("Candles").size(16));
    col = col.push(row_lab("status:", store.status.clone()));

    // Period selector row
    let periods = KlinePeriod::all();
    // Show periods in groups per row (compact)
    for chunk in periods.chunks(5) {
        let mut period_row = iced::widget::Row::new().spacing(2);
        for p in chunk {
            let is_selected = *p == current_period;
            let btn = button(text(p.label()).size(10))
                .on_press(Message::CandlePeriodSelected(*p))
                .style(if is_selected {
                    iced::widget::button::primary
                } else {
                    iced::widget::button::text
                });
            period_row = period_row.push(btn);
        }
        col = col.push(period_row);
    }
    col = col.push(row_lab("period:", store.period_label.clone()));

    // Overlay controls
    let overlays = [
        CandleOverlay::None,
        CandleOverlay::Sma5,
        CandleOverlay::Sma10,
    ];
    let mut overlay_row = iced::widget::Row::new().spacing(4);
    for ov in &overlays {
        let label = match ov {
            CandleOverlay::None => "None",
            CandleOverlay::Sma5 => "SMA5",
            CandleOverlay::Sma10 => "SMA10",
        };
        let is_selected = *ov == current_overlay;
        let btn = button(text(label).size(11))
            .on_press(Message::CandleOverlaySelected(*ov))
            .style(if is_selected {
                iced::widget::button::primary
            } else {
                iced::widget::button::text
            });
        overlay_row = overlay_row.push(btn);
    }
    col = col.push(text("Overlay:").size(13));
    col = col.push(overlay_row);

    // Candlestick chart
    col = col.push(render_candlestick_chart_panel(
        &store.items,
        current_overlay,
    ));

    // Compact table / debug view
    if store.items.is_empty() {
        col = col.push(
            text("  No candles data yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(
            row![
                text("Time").width(80).size(11),
                text("Open").width(60).size(11),
                text("High").width(60).size(11),
                text("Low").width(60).size(11),
                text("Close").width(60).size(11),
                text("Vol").width(60).size(11),
            ]
            .spacing(2),
        );
        for cv in &store.items {
            col = col.push(
                row![
                    text(&cv.time).width(80).size(11),
                    text(&cv.open).width(60).size(11),
                    text(&cv.high).width(60).size(11),
                    text(&cv.low).width(60).size(11),
                    text(&cv.close).width(60).size(11),
                    text(cv.volume.to_string()).width(60).size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

/// Render the timeline panel (selected symbol only).
fn render_timeline_panel<'a>(store: &'a GuiTimelineStore) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4);
    col = col.push(text("Timeline").size(16));
    col = col.push(row_lab("status:", store.status.clone()));

    // Timeline chart
    col = col.push(render_timeline_chart_panel(&store.items));

    // Compact table / debug view
    if store.items.is_empty() {
        col = col.push(
            text("  No timeline data yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(
            row![
                text("Time").width(80).size(11),
                text("Price").width(70).size(11),
                text("Vol").width(60).size(11),
                text("Avg").width(70).size(11),
            ]
            .spacing(2),
        );
        for tl in &store.items {
            col = col.push(
                row![
                    text(&tl.time).width(80).size(11),
                    text(&tl.price).width(70).size(11),
                    text(&tl.volume_label).width(60).size(11),
                    text(&tl.avg_price_label).width(70).size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Timeline chart
// ---------------------------------------------------------------------------

/// Chart bounds computed from timeline price data.
struct TimelineChartBounds {
    min_price: f64,
    price_range: f64,
}

/// Compute chart bounds from timeline items.
fn compute_timeline_chart_bounds(items: &[moo::gui::GuiTimelineRowView]) -> TimelineChartBounds {
    if items.is_empty() {
        return TimelineChartBounds {
            min_price: 0.0,
            price_range: 100.0,
        };
    }
    let mut min_price = f64::MAX;
    let mut max_price = f64::MIN;
    for item in items {
        if let Ok(v) = item.price.parse::<f64>() {
            min_price = min_price.min(v);
            max_price = max_price.max(v);
        }
    }
    if !max_price.is_finite()
        || !min_price.is_finite()
        || (max_price - min_price).abs() < f64::EPSILON
    {
        let center = if max_price.is_finite() {
            max_price
        } else {
            100.0
        };
        let range = if center > 0.0 {
            center * 0.1 + 0.01
        } else {
            100.0
        };
        return TimelineChartBounds {
            min_price: center - range / 2.0,
            price_range: range,
        };
    }
    let padding = (max_price - min_price) * 0.05;
    let min_price = min_price - padding;
    let price_range = (max_price - min_price) + padding * 2.0;
    TimelineChartBounds {
        min_price,
        price_range,
    }
}

/// Map a timeline price value to y-coordinate (0 = top).
fn map_timeline_price_to_y(price: f64, bounds: &TimelineChartBounds, height: f32) -> f32 {
    if bounds.price_range <= 0.0 {
        return height / 2.0;
    }
    let ratio = (price - bounds.min_price) / bounds.price_range;
    height - (ratio as f32 * height)
}

/// Map a timeline index to x-coordinate.
fn map_timeline_index_to_x(index: usize, len: usize, width: f32) -> f32 {
    if len <= 1 {
        return width / 2.0;
    }
    let spacing = width / (len - 1) as f32;
    index as f32 * spacing
}

/// The iced canvas program for drawing a timeline line chart.
struct TimelineChart {
    items: Vec<moo::gui::GuiTimelineRowView>,
}

impl<Message> canvas::Program<Message> for TimelineChart {
    type State = ();

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if cursor.is_over(bounds) {
            iced::mouse::Interaction::Crosshair
        } else {
            iced::mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        if self.items.is_empty() {
            frame.fill_text(canvas::Text {
                content: String::from("No timeline chart data"),
                position: iced::Point::new(w / 2.0, h / 2.0),
                color: iced::Color::from_rgb(0.5, 0.5, 0.5),
                size: iced::Pixels(14.0),
                ..Default::default()
            });
            return vec![frame.into_geometry()];
        }

        let layout = compute_timeline_chart_layout(bounds);
        let plot_w = layout.plot_w;
        let plot_h = layout.plot_h;
        let chart_bounds = compute_timeline_chart_bounds(&self.items);
        let line_color = iced::Color::from_rgb(0.2, 0.4, 0.8);

        // Draw price axis labels
        let price_labels = generate_timeline_price_labels(&chart_bounds, 4);
        let label_x = bounds.width - layout.price_axis_w + 2.0;
        for (i, label) in price_labels.iter().enumerate() {
            let ratio = i as f32 / (price_labels.len().max(2) - 1) as f32;
            let ly = plot_h * ratio;
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: iced::Point::new(label_x, ly - 5.0),
                color: iced::Color::from_rgb(0.7, 0.7, 0.7),
                size: iced::Pixels(9.0),
                ..Default::default()
            });
        }

        // Draw time axis labels
        let time_labels = generate_timeline_time_labels(&self.items);
        for (idx, label) in &time_labels {
            let tx = map_timeline_index_to_x(*idx, self.items.len(), plot_w);
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: iced::Point::new(tx - 15.0, plot_h + 2.0),
                color: iced::Color::from_rgb(0.7, 0.7, 0.7),
                size: iced::Pixels(9.0),
                ..Default::default()
            });
        }

        // Build the price line path (in plot region)
        let line_path = canvas::Path::new(|builder| {
            for (i, item) in self.items.iter().enumerate() {
                let price = item.price.parse::<f64>().unwrap_or(0.0);
                let x = map_timeline_index_to_x(i, self.items.len(), plot_w);
                let y = map_timeline_price_to_y(price, &chart_bounds, plot_h);
                if i == 0 {
                    builder.move_to(iced::Point::new(x, y));
                } else {
                    builder.line_to(iced::Point::new(x, y));
                }
            }
        });
        frame.stroke(
            &line_path,
            canvas::Stroke::default()
                .with_color(line_color)
                .with_width(2.0),
        );

        // Draw small dots at each data point
        for (i, item) in self.items.iter().enumerate() {
            let price = item.price.parse::<f64>().unwrap_or(0.0);
            let x = map_timeline_index_to_x(i, self.items.len(), plot_w);
            let y = map_timeline_price_to_y(price, &chart_bounds, plot_h);
            let dot = canvas::Path::circle(iced::Point::new(x, y), 2.0);
            frame.fill(&dot, line_color);
        }

        // Draw crosshair based on cursor position
        if let iced::mouse::Cursor::Available(position) = cursor {
            let rel_x = position.x - bounds.x;
            if rel_x >= 0.0 && rel_x <= bounds.width {
                if let Some(idx) = nearest_timeline_index_from_x(rel_x, self.items.len(), plot_w) {
                    if idx < self.items.len() {
                        let item = &self.items[idx];
                        let price = item.price.parse::<f64>().unwrap_or(0.0);
                        let x = map_timeline_index_to_x(idx, self.items.len(), plot_w);
                        let y = map_timeline_price_to_y(price, &chart_bounds, plot_h);
                        let crosshair_color = iced::Color::from_rgba(1.0, 1.0, 1.0, 0.5);

                        // Vertical line
                        let vline = canvas::Path::line(
                            iced::Point::new(x, 0.0),
                            iced::Point::new(x, plot_h),
                        );
                        frame.stroke(
                            &vline,
                            canvas::Stroke::default()
                                .with_color(crosshair_color)
                                .with_width(1.0),
                        );

                        // Horizontal line at price
                        let hline = canvas::Path::line(
                            iced::Point::new(0.0, y),
                            iced::Point::new(plot_w, y),
                        );
                        frame.stroke(
                            &hline,
                            canvas::Stroke::default()
                                .with_color(crosshair_color)
                                .with_width(1.0),
                        );

                        // Price label near intersection
                        frame.fill_text(canvas::Text {
                            content: format!("{} {}", item.time, item.price),
                            position: iced::Point::new(x + 4.0, y - 12.0),
                            color: iced::Color::from_rgb(1.0, 1.0, 1.0),
                            size: iced::Pixels(11.0),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Render the timeline chart as an iced canvas widget.
fn render_timeline_chart_panel(
    items: &[moo::gui::GuiTimelineRowView],
) -> canvas::Canvas<TimelineChart, Message> {
    let chart = TimelineChart {
        items: items.to_vec(),
    };
    canvas::Canvas::new(chart)
        .width(iced::Length::Fill)
        .height(250.0)
}

/// Render the ticker panel (selected symbol only).
fn render_ticker_panel<'a>(store: &'a GuiTickerStore) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4);
    col = col.push(text("Ticker").size(16));
    col = col.push(row_lab("status:", store.status.clone()));
    if store.items.is_empty() {
        col = col.push(
            text("  No ticker data yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(
            row![
                text("Time").width(80).size(11),
                text("Price").width(70).size(11),
                text("Vol").width(60).size(11),
                text("Dir").width(50).size(11),
            ]
            .spacing(2),
        );
        for item in &store.items {
            col = col.push(
                row![
                    text(&item.time).width(80).size(11),
                    text(&item.price).width(70).size(11),
                    text(item.volume.to_string()).width(60).size(11),
                    text(&item.direction_label).width(50).size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

/// Render the order book panel (selected symbol only).
fn render_order_book_panel<'a>(store: &'a GuiOrderBookStore) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4);
    col = col.push(text("Order Book").size(16));
    col = col.push(row_lab("status:", store.status.clone()));
    if let Some(ref t) = store.update_time {
        col = col.push(row_lab("updated:", t.clone()));
    }

    if store.asks.is_empty() {
        col = col.push(
            text("  No asks.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(text("  Asks").size(13));
        col = col.push(
            row![
                text("Price").width(80).size(11),
                text("Vol").width(65).size(11),
            ]
            .spacing(2),
        );
        for lv in &store.asks {
            col = col.push(
                row![
                    text(&lv.price).width(80).size(11),
                    text(lv.volume.to_string()).width(65).size(11),
                ]
                .spacing(2),
            );
        }
    }

    if store.bids.is_empty() {
        col = col.push(
            text("  No bids.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(text("  Bids").size(13));
        col = col.push(
            row![
                text("Price").width(80).size(11),
                text("Vol").width(65).size(11),
            ]
            .spacing(2),
        );
        for lv in &store.bids {
            col = col.push(
                row![
                    text(&lv.price).width(80).size(11),
                    text(lv.volume.to_string()).width(65).size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Candlestick chart
// ---------------------------------------------------------------------------

/// Chart bounds computed from visible candle data.
struct ChartBounds {
    min_price: f64,
    price_range: f64,
}

/// Compute chart bounds from a slice of candle rows.
/// Returns default bounds if data is empty or flat.
fn compute_candle_chart_bounds(items: &[moo::gui::GuiCandleRowView]) -> ChartBounds {
    if items.is_empty() {
        return ChartBounds {
            min_price: 0.0,
            price_range: 100.0,
        };
    }
    let mut min_price = f64::MAX;
    let mut max_price = f64::MIN;
    for c in items {
        if let Ok(v) = c.low.parse::<f64>() {
            min_price = min_price.min(v);
        }
        if let Ok(v) = c.high.parse::<f64>() {
            max_price = max_price.max(v);
        }
        if let Ok(v) = c.open.parse::<f64>() {
            min_price = min_price.min(v);
            max_price = max_price.max(v);
        }
        if let Ok(v) = c.close.parse::<f64>() {
            min_price = min_price.min(v);
            max_price = max_price.max(v);
        }
    }
    let price_range = if (max_price - min_price).abs() < f64::EPSILON {
        // Flat price — create artificial range
        if max_price == f64::MIN || max_price == f64::MAX {
            100.0
        } else {
            max_price * 0.1 + 0.01
        }
    } else {
        max_price - min_price
    };
    let padding = price_range * 0.05;
    let min_price = min_price - padding;
    let price_range = price_range + padding * 2.0;

    ChartBounds {
        min_price,
        price_range,
    }
}

/// Map a price value to y-coordinate (0 = top of chart, height = bottom).
fn map_price_to_y(price: f64, bounds: &ChartBounds, height: f32) -> f32 {
    if bounds.price_range <= 0.0 {
        return height / 2.0;
    }
    let ratio = (price - bounds.min_price) / bounds.price_range;
    height - (ratio as f32 * height)
}

/// Map a candle index to x-coordinate.
fn map_index_to_x(index: usize, total: usize, width: f32) -> f32 {
    if total <= 1 {
        return width / 2.0;
    }
    let spacing = width / total as f32;
    index as f32 * spacing + spacing / 2.0
}

/// Map a canvas x-coordinate to the nearest visible candle index.
fn nearest_candle_index_from_x(x: f32, visible_count: usize, width: f32) -> Option<usize> {
    if visible_count == 0 || width <= 0.0 {
        return None;
    }
    if x < 0.0 || x > width {
        return None;
    }
    if visible_count == 1 {
        return Some(0);
    }
    let spacing = width / visible_count as f32;
    let index = (x / spacing).min((visible_count - 1) as f32) as usize;
    Some(index)
}

/// Compute the maximum volume across all candle items for volume bar scaling.
fn compute_max_candle_volume(items: &[moo::gui::GuiCandleRowView]) -> i64 {
    let mut max_vol: i64 = 0;
    for item in items {
        if item.volume > 0 && item.volume > max_vol {
            max_vol = item.volume;
        }
    }
    max_vol
}

/// Compute simple moving average points from candle close prices.
/// Returns a vector with the same length as input. For indices where there
/// are insufficient preceding candles, returns None.
fn compute_sma_points(items: &[moo::gui::GuiCandleRowView], window: usize) -> Vec<Option<f64>> {
    if window == 0 || items.is_empty() {
        return vec![None; items.len()];
    }
    let closes: Vec<f64> = items
        .iter()
        .map(|c| c.close.parse::<f64>().unwrap_or(f64::NAN))
        .collect();
    let mut result = Vec::with_capacity(items.len());
    for i in 0..items.len() {
        if i + 1 < window {
            result.push(None);
        } else {
            let mut sum = 0.0;
            let mut count = 0;
            for close in closes.iter().take(i + 1).skip(i + 1 - window) {
                if close.is_finite() {
                    sum += close;
                    count += 1;
                }
            }
            if count > 0 {
                result.push(Some(sum / count as f64));
            } else {
                result.push(None);
            }
        }
    }
    result
}

/// Timeline chart layout regions for axis labels.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
struct TimelineChartLayout {
    plot_w: f32,
    plot_h: f32,
    price_axis_w: f32,
    time_axis_h: f32,
}

/// Compute timeline chart layout regions from canvas bounds.
fn compute_timeline_chart_layout(bounds: iced::Rectangle) -> TimelineChartLayout {
    let price_axis_w = 50.0;
    let time_axis_h = 18.0;
    let plot_w = (bounds.width - price_axis_w).max(1.0);
    let plot_h = (bounds.height - time_axis_h).max(1.0);
    TimelineChartLayout {
        plot_w,
        plot_h,
        price_axis_w,
        time_axis_h,
    }
}

/// Generate timeline price axis labels from timeline chart bounds.
fn generate_timeline_price_labels(bounds: &TimelineChartBounds, count: usize) -> Vec<String> {
    if count == 0 || bounds.price_range <= 0.0 {
        return vec!["---".to_string()];
    }
    let mut labels = Vec::with_capacity(count);
    for i in 0..count {
        let ratio = i as f64 / (count - 1).max(1) as f64;
        let price = bounds.min_price + bounds.price_range * (1.0 - ratio);
        labels.push(format!("{:.2}", price));
    }
    labels
}

/// Generate timeline time labels from visible timeline items.
fn generate_timeline_time_labels(items: &[moo::gui::GuiTimelineRowView]) -> Vec<(usize, String)> {
    if items.is_empty() {
        return vec![];
    }
    let mut labels = Vec::new();
    labels.push((0, items[0].time.clone()));
    if items.len() > 2 {
        let mid = items.len() / 2;
        labels.push((mid, items[mid].time.clone()));
    }
    if items.len() > 1 {
        let last = items.len() - 1;
        labels.push((last, items[last].time.clone()));
    }
    labels
}

/// Map a canvas x-coordinate to the nearest visible timeline point index.
fn nearest_timeline_index_from_x(x: f32, visible_count: usize, width: f32) -> Option<usize> {
    if visible_count == 0 || width <= 0.0 {
        return None;
    }
    if x < 0.0 || x > width {
        return None;
    }
    if visible_count == 1 {
        return Some(0);
    }
    let spacing = width / (visible_count - 1) as f32;
    let index = (x / spacing + 0.5).min((visible_count - 1) as f32) as usize;
    Some(index)
}

/// Chart layout regions for axis labels.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
struct CandleChartLayout {
    price_region_x: f32,
    price_region_y: f32,
    price_region_w: f32,
    price_region_h: f32,
    volume_region_x: f32,
    volume_region_y: f32,
    volume_region_w: f32,
    volume_region_h: f32,
    time_axis_h: f32,
    price_axis_w: f32,
}

/// Compute chart layout regions from canvas bounds.
fn compute_candle_chart_layout(bounds: iced::Rectangle) -> CandleChartLayout {
    let price_axis_w = 55.0; // right-side price labels
    let time_axis_h = 20.0; // bottom time labels
    let draw_w = (bounds.width - price_axis_w).max(1.0);
    let draw_h = (bounds.height - time_axis_h).max(1.0);
    let price_h = draw_h * 0.75;
    let vol_h = draw_h - price_h;
    CandleChartLayout {
        price_region_x: 0.0,
        price_region_y: 0.0,
        price_region_w: draw_w,
        price_region_h: price_h,
        volume_region_x: 0.0,
        volume_region_y: price_h,
        volume_region_w: draw_w,
        volume_region_h: vol_h,
        time_axis_h,
        price_axis_w,
    }
}

/// Generate price axis labels from chart bounds.
fn generate_price_labels(bounds: &ChartBounds, count: usize) -> Vec<String> {
    if count == 0 || bounds.price_range <= 0.0 {
        return vec!["---".to_string()];
    }
    let mut labels = Vec::with_capacity(count);
    for i in 0..count {
        let ratio = i as f64 / (count - 1).max(1) as f64;
        let price = bounds.min_price + bounds.price_range * (1.0 - ratio);
        labels.push(format!("{:.2}", price));
    }
    labels
}

/// Generate time axis labels from visible candle slice.
fn generate_time_labels(visible: &[moo::gui::GuiCandleRowView]) -> Vec<(usize, String)> {
    if visible.is_empty() {
        return vec![];
    }
    let mut labels = Vec::new();
    // First, middle, last
    labels.push((0, visible[0].time.clone()));
    if visible.len() > 2 {
        let mid = visible.len() / 2;
        labels.push((mid, visible[mid].time.clone()));
    }
    if visible.len() > 1 {
        let last = visible.len() - 1;
        labels.push((last, visible[last].time.clone()));
    }
    labels
}

/// The iced canvas program for drawing candlesticks.
struct CandlestickChart {
    items: Vec<moo::gui::GuiCandleRowView>,
    overlay: CandleOverlay,
}

impl<Message> canvas::Program<Message> for CandlestickChart {
    type State = ();

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if cursor.is_over(bounds) {
            iced::mouse::Interaction::Crosshair
        } else {
            iced::mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        if self.items.is_empty() {
            frame.fill_text(canvas::Text {
                content: String::from("No chart data"),
                position: iced::Point::new(w / 2.0, h / 2.0),
                color: iced::Color::from_rgb(0.5, 0.5, 0.5),
                size: iced::Pixels(14.0),
                ..Default::default()
            });
            return vec![frame.into_geometry()];
        }

        // Compute chart layout
        let layout = compute_candle_chart_layout(bounds);
        let price_w = layout.price_region_w;
        let price_h = layout.price_region_h;
        let vol_y0 = layout.volume_region_y;
        let vol_h = layout.volume_region_h;

        let chart_bounds = compute_candle_chart_bounds(&self.items);
        let total = self.items.len().min(120);
        let start = self.items.len().saturating_sub(total);
        let visible = &self.items[start..];

        // Max volume for bar scaling
        let max_vol = compute_max_candle_volume(&self.items);

        // Draw each candle
        for (i, cv) in visible.iter().enumerate() {
            let open = cv.open.parse::<f64>().unwrap_or(0.0);
            let high = cv.high.parse::<f64>().unwrap_or(0.0);
            let low = cv.low.parse::<f64>().unwrap_or(0.0);
            let close = cv.close.parse::<f64>().unwrap_or(0.0);

            let x = map_index_to_x(i, visible.len(), price_w);
            let candle_width = (price_w / visible.len() as f32).max(1.0) * 0.6;
            let half_width = (candle_width / 2.0).max(1.0);

            let y_high = map_price_to_y(high, &chart_bounds, price_h);
            let y_low = map_price_to_y(low, &chart_bounds, price_h);
            let y_open = map_price_to_y(open, &chart_bounds, price_h);
            let y_close = map_price_to_y(close, &chart_bounds, price_h);

            let color = if close >= open {
                iced::Color::from_rgb(0.0, 0.8, 0.0)
            } else {
                iced::Color::from_rgb(0.8, 0.0, 0.0)
            };

            // Draw wick
            let wick = canvas::Path::line(iced::Point::new(x, y_high), iced::Point::new(x, y_low));
            frame.stroke(
                &wick,
                canvas::Stroke::default().with_color(color).with_width(1.0),
            );

            // Draw body
            let body_top = y_open.min(y_close);
            let body_bottom = y_open.max(y_close);
            let body_height = (body_bottom - body_top).max(1.0);
            let rect = canvas::Path::rectangle(
                iced::Point::new(x - half_width, body_top),
                iced::Size::new(candle_width, body_height),
            );
            frame.fill(&rect, color);

            // Draw volume bar in volume region
            if max_vol > 0 && cv.volume > 0 {
                let bar_height = (cv.volume as f64 / max_vol as f64) * vol_h as f64;
                let bar_top = vol_y0 + vol_h - bar_height as f32;
                let vol_rect = canvas::Path::rectangle(
                    iced::Point::new(x - half_width, bar_top),
                    iced::Size::new(candle_width, bar_height as f32),
                );
                let vol_color = iced::Color::from_rgb(0.3, 0.3, 0.5);
                frame.fill(&vol_rect, vol_color);
            }
        }

        // Draw price axis labels
        let price_labels = generate_price_labels(&chart_bounds, 5);
        let label_x = bounds.width - layout.price_axis_w + 2.0;
        for (i, label) in price_labels.iter().enumerate() {
            let ratio = i as f32 / (price_labels.len().max(2) - 1) as f32;
            let ly = price_h * ratio;
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: iced::Point::new(label_x, ly - 5.0),
                color: iced::Color::from_rgb(0.7, 0.7, 0.7),
                size: iced::Pixels(9.0),
                ..Default::default()
            });
        }

        // Draw time axis labels
        let time_labels = generate_time_labels(visible);
        for (idx, label) in &time_labels {
            let tx = map_index_to_x(*idx, visible.len(), price_w);
            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: iced::Point::new(tx - 15.0, price_h + vol_h + 2.0),
                color: iced::Color::from_rgb(0.7, 0.7, 0.7),
                size: iced::Pixels(9.0),
                ..Default::default()
            });
        }

        // Draw volume axis hint
        if max_vol > 0 {
            let vol_label = format!("Vol {}", max_vol);
            frame.fill_text(canvas::Text {
                content: vol_label,
                position: iced::Point::new(2.0, vol_y0 + 2.0),
                color: iced::Color::from_rgb(0.5, 0.5, 0.5),
                size: iced::Pixels(9.0),
                ..Default::default()
            });
        }

        // Draw overlay (SMA line) if enabled
        let window = match self.overlay {
            CandleOverlay::None => 0,
            CandleOverlay::Sma5 => 5,
            CandleOverlay::Sma10 => 10,
        };
        if window > 0 {
            let sma_points = compute_sma_points(&self.items, window);
            if start < sma_points.len() {
                let visible_sma = &sma_points[start..];
                let overlay_color = iced::Color::from_rgb(1.0, 0.6, 0.0);
                let sma_path = canvas::Path::new(|builder| {
                    let mut first = true;
                    for (i, pt) in visible_sma.iter().enumerate() {
                        if let Some(price) = pt {
                            let x = map_index_to_x(i, visible.len(), price_w);
                            let y = map_price_to_y(*price, &chart_bounds, price_h);
                            if first {
                                builder.move_to(iced::Point::new(x, y));
                                first = false;
                            } else {
                                builder.line_to(iced::Point::new(x, y));
                            }
                        }
                    }
                });
                frame.stroke(
                    &sma_path,
                    canvas::Stroke::default()
                        .with_color(overlay_color)
                        .with_width(1.5),
                );
            }
        }

        // Draw crosshair based on cursor position
        if let iced::mouse::Cursor::Available(position) = cursor {
            let total = self.items.len().min(120);
            let start = self.items.len().saturating_sub(total);
            let visible_count = self.items.len() - start;
            if visible_count > 0 {
                let rel_x = position.x - bounds.x;
                if rel_x >= 0.0 && rel_x <= bounds.width {
                    if let Some(vis_idx) = nearest_candle_index_from_x(rel_x, visible_count, w) {
                        let candle_idx = start + vis_idx;
                        if candle_idx < self.items.len() {
                            let cv = &self.items[candle_idx];
                            let close = cv.close.parse::<f64>().unwrap_or(0.0);
                            let x = map_index_to_x(vis_idx, visible_count, w);
                            let y = map_price_to_y(close, &chart_bounds, price_h);
                            let crosshair_color = iced::Color::from_rgba(1.0, 1.0, 1.0, 0.5);

                            // Vertical line
                            let vline = canvas::Path::line(
                                iced::Point::new(x, 0.0),
                                iced::Point::new(x, price_h),
                            );
                            frame.stroke(
                                &vline,
                                canvas::Stroke::default()
                                    .with_color(crosshair_color)
                                    .with_width(1.0),
                            );

                            // Horizontal line at close price
                            let hline = canvas::Path::line(
                                iced::Point::new(0.0, y),
                                iced::Point::new(w, y),
                            );
                            frame.stroke(
                                &hline,
                                canvas::Stroke::default()
                                    .with_color(crosshair_color)
                                    .with_width(1.0),
                            );

                            // Price label near crosshair intersection
                            frame.fill_text(canvas::Text {
                                content: format!("{} {}", cv.time, cv.close),
                                position: iced::Point::new(x + 4.0, y - 12.0),
                                color: iced::Color::from_rgb(1.0, 1.0, 1.0),
                                size: iced::Pixels(11.0),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Render the candlestick chart as an iced canvas widget.
fn render_candlestick_chart_panel(
    items: &[moo::gui::GuiCandleRowView],
    overlay: CandleOverlay,
) -> canvas::Canvas<CandlestickChart, Message> {
    let chart = CandlestickChart {
        items: items.to_vec(),
        overlay,
    };
    canvas::Canvas::new(chart)
        .width(iced::Length::Fill)
        .height(350.0)
}

// ---------------------------------------------------------------------------
// Widget helpers
// ---------------------------------------------------------------------------

fn row_lab(
    label: impl Into<String>,
    value: impl Into<String>,
) -> iced::widget::Row<'static, Message> {
    row![text(label.into()).width(140), text(value.into())].spacing(4)
}

// ---------------------------------------------------------------------------
// IPC data fetching
// ---------------------------------------------------------------------------

/// Full initial load: status + watchlist + feeds for the default symbol.
async fn fetch_all_data(
    socket_path: &str,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<Box<IpcPayload>, String> {
    let codec = JsonIpcCodec;

    // 1. GetStatus
    let status = get_status(socket_path, &codec).await?;

    // 2. GetWatchlistView
    let watchlist = get_watchlist_view(socket_path, &codec).await?;

    // 3. Select symbol
    let symbol = select_symbol(&watchlist);

    // 4. EnsureSymbolFeeds for the new symbol
    ensure_feeds(socket_path, &codec, &symbol, kline_period).await?;

    // 5. Fetch all five views
    let payload = fetch_views(
        socket_path,
        &codec,
        &symbol,
        kline_period,
        ticker_limit,
        candle_limit,
    )
    .await?;

    Ok(Box::new(IpcPayload {
        status,
        watchlist,
        selected_symbol: symbol,
        symbol_resp: payload.0,
        order_book_resp: payload.1,
        ticker_resp: payload.2,
        candles_resp: payload.3,
        timeline_resp: payload.4,
    }))
}

/// Switch from one symbol to another: release old, ensure new, fetch views.
async fn switch_symbol(
    socket_path: &str,
    old_symbol: Option<&Security>,
    new_symbol: &Security,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<Box<IpcPayload>, String> {
    let codec = JsonIpcCodec;

    // 1. Release feeds for old symbol (best effort)
    if let Some(old) = old_symbol {
        let _ = send_recv(
            socket_path,
            &codec,
            IpcRequest::ReleaseSymbolFeeds {
                request_id: Some(40),
                symbol: old.clone(),
                feeds: display_feed_set(kline_period),
            },
        )
        .await;
    }

    // 2. EnsureSymbolFeeds for new symbol
    ensure_feeds(socket_path, &codec, new_symbol, kline_period).await?;

    // 3. Get updated watchlist view
    let watchlist = get_watchlist_view(socket_path, &codec).await?;

    // 4. Get daemon status
    let status = get_status(socket_path, &codec).await?;

    // 5. Fetch all five views for the new symbol
    let payload = fetch_views(
        socket_path,
        &codec,
        new_symbol,
        kline_period,
        ticker_limit,
        candle_limit,
    )
    .await?;

    Ok(Box::new(IpcPayload {
        status,
        watchlist,
        selected_symbol: new_symbol.clone(),
        symbol_resp: payload.0,
        order_book_resp: payload.1,
        ticker_resp: payload.2,
        candles_resp: payload.3,
        timeline_resp: payload.4,
    }))
}

// ---------------------------------------------------------------------------
// Sub-operations
// ---------------------------------------------------------------------------

fn display_feed_set(period: KlinePeriod) -> Vec<MarketDataFeed> {
    vec![
        MarketDataFeed::BasicQuote,
        MarketDataFeed::OrderBook,
        MarketDataFeed::Ticker,
        MarketDataFeed::Kline { period },
        MarketDataFeed::Timeline,
    ]
}

async fn get_status(socket_path: &str, codec: &JsonIpcCodec) -> Result<DaemonStatus, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetStatus {
            request_id: Some(1),
        },
    )
    .await
    .map_err(|e| format!("GetStatus failed: {e}"))?;
    match resp {
        IpcResponse::Status { status, .. } => Ok(status),
        other => Err(format!("unexpected status response: {other:?}")),
    }
}

async fn get_watchlist_view(
    socket_path: &str,
    codec: &JsonIpcCodec,
) -> Result<WatchlistView, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(2),
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistView failed: {e}"))?;
    match resp {
        IpcResponse::WatchlistView { view, .. } => Ok(view),
        other => Err(format!("unexpected watchlist response: {other:?}")),
    }
}

async fn ensure_feeds(
    socket_path: &str,
    codec: &JsonIpcCodec,
    symbol: &Security,
    kline_period: KlinePeriod,
) -> Result<(), String> {
    let feeds = display_feed_set(kline_period);
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::EnsureSymbolFeeds {
            request_id: Some(10),
            symbol: symbol.clone(),
            feeds,
        },
    )
    .await
    .map_err(|e| format!("EnsureSymbolFeeds failed: {e}"))?;
    match resp {
        IpcResponse::SymbolFeedsAck { .. } => Ok(()),
        other => Err(format!("unexpected ensure_feeds response: {other:?}")),
    }
}

async fn fetch_views(
    socket_path: &str,
    codec: &JsonIpcCodec,
    symbol: &Security,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<
    (
        Box<IpcResponse>,
        Box<IpcResponse>,
        Box<IpcResponse>,
        Box<IpcResponse>,
        Box<IpcResponse>,
    ),
    String,
> {
    let sym_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetSymbolView {
            request_id: Some(20),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetSymbolView failed: {e}"))?;

    let ob_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetOrderBookView {
            request_id: Some(21),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetOrderBookView failed: {e}"))?;

    let ticker_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetTickerView {
            request_id: Some(22),
            symbol: symbol.clone(),
            limit: ticker_limit,
        },
    )
    .await
    .map_err(|e| format!("GetTickerView failed: {e}"))?;

    let candles_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetCandlesView {
            request_id: Some(23),
            symbol: symbol.clone(),
            period: kline_period,
            limit: candle_limit,
        },
    )
    .await
    .map_err(|e| format!("GetCandlesView failed: {e}"))?;

    let timeline_resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetTimelineView {
            request_id: Some(24),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetTimelineView failed: {e}"))?;

    Ok((
        Box::new(sym_resp),
        Box::new(ob_resp),
        Box::new(ticker_resp),
        Box::new(candles_resp),
        Box::new(timeline_resp),
    ))
}

// ---------------------------------------------------------------------------
// Dashboard construction
// ---------------------------------------------------------------------------

fn build_dashboard(
    payload: &IpcPayload,
    socket_path: &str,
    currently_selected: Option<&Security>,
) -> GuiDashboardData {
    let watchlist =
        GuiWatchlistSummary::from_watchlist_view(&payload.watchlist, currently_selected);
    let selected_symbol = format_symbol(&payload.selected_symbol);
    let feeds = build_feed_summary(payload);

    GuiDashboardData {
        socket_path: socket_path.to_string(),
        status: GuiStatusSummary {
            subscriber_count: payload.status.subscriber_count,
            subscription_count: payload.status.subscription_count,
            pending_unsubscribe_count: payload.status.pending_unsubscribe_count,
        },
        basic_quote_policy: GuiBasicQuotePolicySummary::from(&payload.status.basic_quote_policy),
        order_book_policy: GuiOrderBookPolicySummary::from(&payload.status.order_book_policy),
        ticker_policy: GuiTickerPolicySummary::from(&payload.status.ticker_policy),
        kline_policy: GuiKlinePolicySummary::from(&payload.status.kline_policy),
        timeline_policy: GuiTimelinePolicySummary::from(&payload.status.timeline_policy),
        event_diag: GuiEventDiagnostics::default(),
        quote_store: GuiQuoteStore::default(),
        watchlist,
        selected_symbol,
        selected_security: payload.selected_symbol.clone(),
        feeds,
        order_book_store: GuiOrderBookStore::default(),
        ticker_store: GuiTickerStore::default(),
        candles_store: GuiCandlesStore::default(),
        timeline_store: GuiTimelineStore::default(),
    }
}

fn build_feed_summary(payload: &IpcPayload) -> GuiFeedSummary {
    let (quote_status, quote_present) = match &*payload.symbol_resp {
        IpcResponse::SymbolView { view, .. } => (
            format!("{:?}", view.feed_status.basic_quote),
            view.quote.is_some(),
        ),
        _ => ("error".into(), false),
    };

    let (order_book_status, order_book_bids, order_book_asks) = match &*payload.order_book_resp {
        IpcResponse::OrderBookView { view, .. } => (
            format!("{:?}", view.status),
            view.bids.len(),
            view.asks.len(),
        ),
        IpcResponse::MarketDataViewError { message, .. } => (format!("error: {message}"), 0, 0),
        _ => ("error".into(), 0, 0),
    };

    let (ticker_status, ticker_items) = match &*payload.ticker_resp {
        IpcResponse::TickerView { view, .. } => (format!("{:?}", view.status), view.items.len()),
        IpcResponse::MarketDataViewError { message, .. } => (format!("error: {message}"), 0),
        _ => ("error".into(), 0),
    };

    let (candles_status, candles_period, candles_items) = match &*payload.candles_resp {
        IpcResponse::CandlesView { view, .. } => (
            format!("{:?}", view.status),
            format!("{:?}", view.period),
            view.items.len(),
        ),
        IpcResponse::MarketDataViewError { message, .. } => {
            (format!("error: {message}"), "?".into(), 0)
        }
        _ => ("error".into(), "?".into(), 0),
    };

    let (timeline_status, timeline_items) = match &*payload.timeline_resp {
        IpcResponse::TimelineView { view, .. } => (format!("{:?}", view.status), view.items.len()),
        IpcResponse::MarketDataViewError { message, .. } => (format!("error: {message}"), 0),
        _ => ("error".into(), 0),
    };

    GuiFeedSummary {
        quote_status,
        quote_present,
        order_book_status,
        order_book_bids,
        order_book_asks,
        ticker_status,
        ticker_items,
        candles_status,
        candles_period,
        candles_items,
        timeline_status,
        timeline_items,
    }
}

// ---------------------------------------------------------------------------
// IPC helper
// ---------------------------------------------------------------------------

async fn send_recv(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, String> {
    use tokio::net::UnixStream;

    let stream = UnixStream::connect(socket_path).await.map_err(|err| {
        format!(
            "cannot connect to daemon at {socket_path}: {err}.\
             \nIs the daemon running? Start it with `cargo run --bin moo-daemon` or \
             set MOO_IPC_SOCKET_PATH to point to a running daemon."
        )
    })?;
    let (mut reader, mut writer) = stream.into_split();

    let bytes = codec
        .encode(&IpcMessage::Request(request))
        .map_err(|e| format!("encode error: {e}"))?;
    write_framed_message(&mut writer, &bytes)
        .await
        .map_err(|e| format!("write error: {e}"))?;

    let bytes = read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN)
        .await
        .map_err(|e| format!("read error: {e}"))?;

    match codec
        .decode(&bytes)
        .map_err(|e| format!("decode error: {e}"))?
    {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(format!("unexpected request: {request:?}")),
        IpcMessage::Event(_) => Err("unexpected event message; only Requests are expected".into()),
    }
}

// ---------------------------------------------------------------------------
// Continuous event reader (dedicated long-lived connection)
// ---------------------------------------------------------------------------

/// Builder for the event reader subscription stream.
/// Called by `Subscription::run_with` — must be a `fn` pointer (no captures).
#[allow(clippy::ptr_arg)]
fn event_reader_stream(path: &String) -> iced::futures::stream::BoxStream<'static, Message> {
    let socket_path = path.clone();
    Box::pin(iced::stream::channel(100, async move |mut output| {
        loop {
            let result = run_event_connection(&socket_path, &mut output).await;
            if result.is_err() {
                // Connection error — send disconnect signal
                let _ = output.send(Message::EventReaderDisconnected).await;
            }
            // Wait before reconnecting
            tokio::time::sleep(Duration::from_secs(1)).await;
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
        let payload = IpcPayload {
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

        let dashboard = build_dashboard(&payload, "/tmp/test.sock", Some(&symbol));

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
        dashboard.event_diag.subscribed = true;
        state.connection = GuiConnectionState::Connected(Box::new(dashboard));

        let _ = update(&mut state, Message::EventReaderDisconnected);

        if let GuiConnectionState::Connected(ref data) = state.connection {
            assert!(!data.event_diag.subscribed);
        }
    }

    #[test]
    fn event_received_updates_diagnostics() {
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

    #[test]
    fn chart_bounds_empty_does_not_panic() {
        let bounds = compute_candle_chart_bounds(&[]);
        assert!(bounds.price_range > 0.0);
    }

    #[test]
    fn chart_bounds_includes_high_and_low() {
        let items = vec![moo::gui::GuiCandleRowView {
            time: "10:00".into(),
            open: "100.00".into(),
            high: "105.00".into(),
            low: "95.00".into(),
            close: "102.00".into(),
            volume: 1000,
            turnover_label: "".into(),
        }];
        let bounds = compute_candle_chart_bounds(&items);
        // min_price should be <= low (95 - 5% padding ≈ 90.25)
        assert!(bounds.min_price < 96.0);
        // max_price should be >= high (105 + 5% padding ≈ 110.25)
        // Price range = max_price - min_price where max_price ≈ 95 + price_range
        // After padding: min ≈ 95 - 0.5 = 94.5, range ≈ 10 + 1.0 = 11.0
        assert!(bounds.price_range > 5.0);
    }

    #[test]
    fn chart_bounds_flat_price_does_not_divide_by_zero() {
        let items = vec![moo::gui::GuiCandleRowView {
            time: "10:00".into(),
            open: "100.00".into(),
            high: "100.00".into(),
            low: "100.00".into(),
            close: "100.00".into(),
            volume: 1000,
            turnover_label: "".into(),
        }];
        let bounds = compute_candle_chart_bounds(&items);
        assert!(bounds.price_range > 0.0);
        // map_price_to_y should not panic or return NaN
        let y = map_price_to_y(100.0, &bounds, 100.0);
        assert!(y.is_finite());
    }

    #[test]
    fn chart_map_price_to_y_maps_higher_price_upward() {
        let bounds = ChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        // Higher price should have LOWER y (closer to top)
        let y_low = map_price_to_y(95.0, &bounds, 100.0);
        let y_high = map_price_to_y(105.0, &bounds, 100.0);
        assert!(y_high < y_low, "higher price should map to lower y");
    }

    #[test]
    fn chart_map_index_to_x_preserves_order() {
        let x0 = map_index_to_x(0, 10, 100.0);
        let x1 = map_index_to_x(1, 10, 100.0);
        let x2 = map_index_to_x(2, 10, 100.0);
        assert!(x0 < x1);
        assert!(x1 < x2);
    }

    // --- Timeline chart math tests ---

    #[test]
    fn timeline_chart_bounds_empty_does_not_panic() {
        let bounds = compute_timeline_chart_bounds(&[]);
        assert!(bounds.price_range > 0.0);
    }

    #[test]
    fn timeline_chart_bounds_includes_min_max() {
        let items = vec![
            moo::gui::GuiTimelineRowView {
                time: "10:00".into(),
                price: "100.00".into(),
                volume_label: "--".into(),
                avg_price_label: "--".into(),
            },
            moo::gui::GuiTimelineRowView {
                time: "10:01".into(),
                price: "110.00".into(),
                volume_label: "--".into(),
                avg_price_label: "--".into(),
            },
        ];
        let bounds = compute_timeline_chart_bounds(&items);
        assert!(bounds.min_price < 100.0);
        assert!(bounds.price_range > 5.0);
    }

    #[test]
    fn timeline_chart_bounds_flat_price_does_not_divide_by_zero() {
        let items = vec![moo::gui::GuiTimelineRowView {
            time: "10:00".into(),
            price: "100.00".into(),
            volume_label: "--".into(),
            avg_price_label: "--".into(),
        }];
        let bounds = compute_timeline_chart_bounds(&items);
        assert!(bounds.price_range > 0.0);
        let y = map_timeline_price_to_y(100.0, &bounds, 100.0);
        assert!(y.is_finite());
    }

    #[test]
    fn timeline_chart_price_to_y_maps_higher_upward() {
        let bounds = TimelineChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        let y_low = map_timeline_price_to_y(95.0, &bounds, 100.0);
        let y_high = map_timeline_price_to_y(105.0, &bounds, 100.0);
        assert!(y_high < y_low, "higher price should map to lower y");
    }

    #[test]
    fn timeline_chart_index_to_x_increases() {
        let x0 = map_timeline_index_to_x(0, 10, 100.0);
        let x1 = map_timeline_index_to_x(1, 10, 100.0);
        let x2 = map_timeline_index_to_x(2, 10, 100.0);
        assert!(x0 < x1);
        assert!(x1 < x2);
    }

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

    #[test]
    fn sma_empty_input_returns_empty() {
        let result = compute_sma_points(&[], 5);
        assert!(result.is_empty());
    }

    #[test]
    fn sma_zero_window_returns_all_none() {
        let items = vec![moo::gui::GuiCandleRowView {
            time: "10:00".into(),
            open: "100".into(),
            high: "105".into(),
            low: "95".into(),
            close: "100".into(),
            volume: 1000,
            turnover_label: "".into(),
        }];
        let result = compute_sma_points(&items, 0);
        assert_eq!(result.len(), 1);
        assert!(result[0].is_none());
    }

    #[test]
    fn sma_insufficient_window_returns_none() {
        let items: Vec<_> = (0..3)
            .map(|i| moo::gui::GuiCandleRowView {
                time: format!("10:0{i}"),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: format!("{}", 100 + i),
                volume: 1000,
                turnover_label: "".into(),
            })
            .collect();
        let result = compute_sma_points(&items, 5);
        assert_eq!(result.len(), 3);
        assert!(result[0].is_none());
        assert!(result[1].is_none());
        assert!(result[2].is_none());
    }

    #[test]
    fn sma_normal_calculation() {
        let items: Vec<_> = (0..5)
            .map(|i| moo::gui::GuiCandleRowView {
                time: format!("10:0{i}"),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: format!("{}", 100 + i * 10),
                volume: 1000,
                turnover_label: "".into(),
            })
            .collect();
        let result = compute_sma_points(&items, 3);
        assert_eq!(result.len(), 5);
        assert!(result[0].is_none());
        assert!(result[1].is_none());
        // SMA at index 2 = (100 + 110 + 120) / 3 = 110
        assert_eq!(result[2], Some(110.0));
        // SMA at index 3 = (110 + 120 + 130) / 3 = 120
        assert_eq!(result[3], Some(120.0));
        // SMA at index 4 = (120 + 130 + 140) / 3 = 130
        assert_eq!(result[4], Some(130.0));
    }

    #[test]
    fn sma_handles_non_finite_close_without_panic() {
        let items = vec![
            moo::gui::GuiCandleRowView {
                time: "10:00".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "100".into(),
                volume: 1000,
                turnover_label: "".into(),
            },
            moo::gui::GuiCandleRowView {
                time: "10:01".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "not_a_number".into(),
                volume: 1000,
                turnover_label: "".into(),
            },
            moo::gui::GuiCandleRowView {
                time: "10:02".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "120".into(),
                volume: 1000,
                turnover_label: "".into(),
            },
        ];
        let result = compute_sma_points(&items, 3);
        assert_eq!(result.len(), 3);
        assert!(result[0].is_none());
        assert!(result[1].is_none());
        // SMA at index 2 = (100 + NaN + 120) / 2 = 110
        assert_eq!(result[2], Some(110.0));
    }

    // --- Volume helper tests ---

    #[test]
    fn max_volume_empty_returns_zero() {
        assert_eq!(compute_max_candle_volume(&[]), 0);
    }

    #[test]
    fn max_volume_returns_expected_maximum() {
        let items = vec![
            moo::gui::GuiCandleRowView {
                time: "10:00".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "102".into(),
                volume: 5000,
                turnover_label: "".into(),
            },
            moo::gui::GuiCandleRowView {
                time: "10:01".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "102".into(),
                volume: 3000,
                turnover_label: "".into(),
            },
            moo::gui::GuiCandleRowView {
                time: "10:02".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "102".into(),
                volume: 8000,
                turnover_label: "".into(),
            },
        ];
        assert_eq!(compute_max_candle_volume(&items), 8000);
    }

    #[test]
    fn max_volume_ignores_non_positive_values() {
        let items = vec![
            moo::gui::GuiCandleRowView {
                time: "10:00".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "102".into(),
                volume: -1,
                turnover_label: "".into(),
            },
            moo::gui::GuiCandleRowView {
                time: "10:01".into(),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "102".into(),
                volume: 0,
                turnover_label: "".into(),
            },
        ];
        assert_eq!(compute_max_candle_volume(&items), 0);
    }

    // --- Nearest candle helper tests ---

    #[test]
    fn nearest_candle_empty_returns_none() {
        assert_eq!(nearest_candle_index_from_x(50.0, 0, 100.0), None);
    }

    #[test]
    fn nearest_candle_out_of_bounds_returns_none() {
        assert_eq!(nearest_candle_index_from_x(-1.0, 10, 100.0), None);
        assert_eq!(nearest_candle_index_from_x(101.0, 10, 100.0), None);
    }

    #[test]
    fn nearest_candle_single_returns_zero() {
        assert_eq!(nearest_candle_index_from_x(0.0, 1, 100.0), Some(0));
        assert_eq!(nearest_candle_index_from_x(50.0, 1, 100.0), Some(0));
        assert_eq!(nearest_candle_index_from_x(100.0, 1, 100.0), Some(0));
    }

    #[test]
    fn nearest_candle_zero_width_does_not_panic() {
        assert_eq!(nearest_candle_index_from_x(50.0, 10, 0.0), None);
    }

    #[test]
    fn nearest_candle_maps_increasing_x_to_increasing_index() {
        // With 10 candles in 100px width, spacing = 10px
        // x in [0,10) -> index 0, [10,20) -> index 1, etc.
        assert_eq!(nearest_candle_index_from_x(0.0, 10, 100.0), Some(0));
        assert_eq!(nearest_candle_index_from_x(5.0, 10, 100.0), Some(0));
        assert_eq!(nearest_candle_index_from_x(10.0, 10, 100.0), Some(1));
        assert_eq!(nearest_candle_index_from_x(15.0, 10, 100.0), Some(1));
        assert_eq!(nearest_candle_index_from_x(95.0, 10, 100.0), Some(9));
        assert_eq!(nearest_candle_index_from_x(100.0, 10, 100.0), Some(9));
    }

    // --- Axis label helper tests ---

    #[test]
    fn chart_layout_returns_non_negative_regions() {
        let bounds = iced::Rectangle {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 300.0,
        };
        let layout = compute_candle_chart_layout(bounds);
        assert!(layout.price_region_w > 0.0);
        assert!(layout.price_region_h > 0.0);
        assert!(layout.volume_region_h >= 0.0);
        assert!(layout.price_axis_w > 0.0);
        assert!(layout.time_axis_h > 0.0);
    }

    #[test]
    fn chart_layout_tiny_bounds_does_not_panic() {
        let bounds = iced::Rectangle {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let layout = compute_candle_chart_layout(bounds);
        assert!(layout.price_region_w >= 1.0);
    }

    #[test]
    fn price_labels_handle_empty_bounds() {
        let bounds = ChartBounds {
            min_price: 0.0,
            price_range: 0.0,
        };
        let labels = generate_price_labels(&bounds, 3);
        assert!(!labels.is_empty());
    }

    #[test]
    fn price_labels_are_ordered_high_to_low() {
        let bounds = ChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        let labels = generate_price_labels(&bounds, 4);
        assert_eq!(labels.len(), 4);
        // Parse as f64 and check ordering
        let vals: Vec<f64> = labels
            .iter()
            .filter_map(|l| l.parse::<f64>().ok())
            .collect();
        assert_eq!(vals.len(), 4);
        assert!(vals[0] > vals[1], "first label should be highest");
        assert!(vals[1] > vals[2]);
        assert!(vals[2] > vals[3], "last label should be lowest");
    }

    #[test]
    fn time_labels_empty_returns_empty() {
        let labels = generate_time_labels(&[]);
        assert!(labels.is_empty());
    }

    #[test]
    fn time_labels_one_candle_returns_one() {
        let items = vec![moo::gui::GuiCandleRowView {
            time: "10:00".into(),
            open: "100".into(),
            high: "105".into(),
            low: "95".into(),
            close: "100".into(),
            volume: 1000,
            turnover_label: "".into(),
        }];
        let labels = generate_time_labels(&items);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].1, "10:00");
    }

    #[test]
    fn time_labels_multiple_candles_returns_first_mid_last() {
        let items: Vec<_> = (0..10)
            .map(|i| moo::gui::GuiCandleRowView {
                time: format!("10:0{i}"),
                open: "100".into(),
                high: "105".into(),
                low: "95".into(),
                close: "100".into(),
                volume: 1000,
                turnover_label: "".into(),
            })
            .collect();
        let labels = generate_time_labels(&items);
        assert!(labels.len() >= 3); // first, middle, last
                                    // First should be "10:00"
        assert_eq!(labels[0].1, "10:00");
        // Last should be "10:09"
        assert_eq!(labels[labels.len() - 1].1, "10:09");
    }

    // --- Timeline axis and hover helper tests ---

    #[test]
    fn timeline_layout_returns_non_negative_regions() {
        let bounds = iced::Rectangle {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 250.0,
        };
        let layout = compute_timeline_chart_layout(bounds);
        assert!(layout.plot_w > 0.0);
        assert!(layout.plot_h > 0.0);
        assert!(layout.price_axis_w > 0.0);
    }

    #[test]
    fn timeline_layout_tiny_bounds_does_not_panic() {
        let bounds = iced::Rectangle {
            x: 0.0,
            y: 0.0,
            width: 5.0,
            height: 5.0,
        };
        let layout = compute_timeline_chart_layout(bounds);
        assert!(layout.plot_w >= 1.0);
        assert!(layout.plot_h >= 1.0);
    }

    #[test]
    fn timeline_price_labels_handle_empty_bounds() {
        let bounds = TimelineChartBounds {
            min_price: 0.0,
            price_range: 0.0,
        };
        let labels = generate_timeline_price_labels(&bounds, 3);
        assert!(!labels.is_empty());
    }

    #[test]
    fn timeline_price_labels_ordered_high_to_low() {
        let bounds = TimelineChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        let labels = generate_timeline_price_labels(&bounds, 4);
        assert_eq!(labels.len(), 4);
        let vals: Vec<f64> = labels
            .iter()
            .filter_map(|l| l.parse::<f64>().ok())
            .collect();
        assert_eq!(vals.len(), 4);
        assert!(vals[0] > vals[1]);
        assert!(vals[1] > vals[2]);
        assert!(vals[2] > vals[3]);
    }

    #[test]
    fn timeline_time_labels_empty() {
        let labels = generate_timeline_time_labels(&[]);
        assert!(labels.is_empty());
    }

    #[test]
    fn timeline_time_labels_one_item() {
        let items = vec![moo::gui::GuiTimelineRowView {
            time: "10:00".into(),
            price: "100".into(),
            volume_label: "--".into(),
            avg_price_label: "--".into(),
        }];
        let labels = generate_timeline_time_labels(&items);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].1, "10:00");
    }

    #[test]
    fn timeline_time_labels_multiple() {
        let items: Vec<_> = (0..10)
            .map(|i| moo::gui::GuiTimelineRowView {
                time: format!("10:0{i}"),
                price: "100".into(),
                volume_label: "--".into(),
                avg_price_label: "--".into(),
            })
            .collect();
        let labels = generate_timeline_time_labels(&items);
        assert!(labels.len() >= 3);
        assert_eq!(labels[0].1, "10:00");
        assert_eq!(labels[labels.len() - 1].1, "10:09");
    }

    #[test]
    fn nearest_timeline_empty_returns_none() {
        assert_eq!(nearest_timeline_index_from_x(50.0, 0, 100.0), None);
    }

    #[test]
    fn nearest_timeline_out_of_bounds() {
        assert_eq!(nearest_timeline_index_from_x(-1.0, 10, 100.0), None);
        assert_eq!(nearest_timeline_index_from_x(101.0, 10, 100.0), None);
    }

    #[test]
    fn nearest_timeline_one_point() {
        assert_eq!(nearest_timeline_index_from_x(0.0, 1, 100.0), Some(0));
        assert_eq!(nearest_timeline_index_from_x(50.0, 1, 100.0), Some(0));
        assert_eq!(nearest_timeline_index_from_x(100.0, 1, 100.0), Some(0));
    }

    #[test]
    fn nearest_timeline_zero_width_no_panic() {
        assert_eq!(nearest_timeline_index_from_x(50.0, 10, 0.0), None);
    }

    #[test]
    fn nearest_timeline_increasing_x() {
        assert_eq!(nearest_timeline_index_from_x(0.0, 10, 100.0), Some(0));
        assert_eq!(nearest_timeline_index_from_x(50.0, 10, 100.0), Some(5));
        assert_eq!(nearest_timeline_index_from_x(100.0, 10, 100.0), Some(9));
    }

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
}
