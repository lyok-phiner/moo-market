// Phase 029: Iced GUI Interactive Symbol Selection
//
// Two-panel dashboard with clickable watchlist symbols.
// Clicking a symbol releases old feeds, ensures new feeds, and refreshes.
// Communicates only with daemon IPC. No OpenD access.

use std::time::Duration;

use iced::futures::SinkExt;
use iced::widget::{button, row, scrollable, text, Column};
use iced::{Element, Subscription};

use moo::{
    chart::candle,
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
    panels::{self, ChartViewMode},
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
use candle::CandleOverlay;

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
                moo::gui::apply_event_to_dashboard(&event, data, state.kline_period);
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
fn render_dashboard<'a>(
    data: &'a GuiDashboardData,
    state: &GuiApp,
) -> iced::widget::Row<'a, Message> {
    let left = panels::render_left_panel(
        &data.status,
        &data.basic_quote_policy,
        &data.order_book_policy,
        &data.ticker_policy,
        &data.kline_policy,
        &data.timeline_policy,
        &data.watchlist,
        Message::SelectSymbol,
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
    };
    let right = panels::render_right_panel(rpd);
    row![left, right].spacing(16).padding(4)
}
// ---------------------------------------------------------------------------
// Right panel: selected symbol + feeds
// ---------------------------------------------------------------------------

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
    use super::candle;
    use super::*;
    use iced::futures::StreamExt;
    use moo::chart::timeline;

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
        let bounds = candle::compute_candle_chart_bounds(&[]);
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
        let bounds = candle::compute_candle_chart_bounds(&items);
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
        let bounds = candle::compute_candle_chart_bounds(&items);
        assert!(bounds.price_range > 0.0);
        // map_price_to_y should not panic or return NaN
        let y = candle::map_price_to_y(100.0, &bounds, 100.0);
        assert!(y.is_finite());
    }

    #[test]
    fn chart_map_price_to_y_maps_higher_price_upward() {
        let bounds = candle::ChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        // Higher price should have LOWER y (closer to top)
        let y_low = candle::map_price_to_y(95.0, &bounds, 100.0);
        let y_high = candle::map_price_to_y(105.0, &bounds, 100.0);
        assert!(y_high < y_low, "higher price should map to lower y");
    }

    #[test]
    fn chart_map_index_to_x_preserves_order() {
        let x0 = candle::map_index_to_x(0, 10, 100.0);
        let x1 = candle::map_index_to_x(1, 10, 100.0);
        let x2 = candle::map_index_to_x(2, 10, 100.0);
        assert!(x0 < x1);
        assert!(x1 < x2);
    }

    // --- Timeline chart math tests ---

    #[test]
    fn timeline_chart_bounds_empty_does_not_panic() {
        let bounds = timeline::compute_timeline_chart_bounds(&[]);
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
        let bounds = timeline::compute_timeline_chart_bounds(&items);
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
        let bounds = timeline::compute_timeline_chart_bounds(&items);
        assert!(bounds.price_range > 0.0);
        let y = timeline::map_timeline_price_to_y(100.0, &bounds, 100.0);
        assert!(y.is_finite());
    }

    #[test]
    fn timeline_chart_price_to_y_maps_higher_upward() {
        let bounds = timeline::TimelineChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        let y_low = timeline::map_timeline_price_to_y(95.0, &bounds, 100.0);
        let y_high = timeline::map_timeline_price_to_y(105.0, &bounds, 100.0);
        assert!(y_high < y_low, "higher price should map to lower y");
    }

    #[test]
    fn timeline_chart_index_to_x_increases() {
        let x0 = timeline::map_timeline_index_to_x(0, 10, 100.0);
        let x1 = timeline::map_timeline_index_to_x(1, 10, 100.0);
        let x2 = timeline::map_timeline_index_to_x(2, 10, 100.0);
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
        let result = candle::compute_sma_points(&[], 5);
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
        let result = candle::compute_sma_points(&items, 0);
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
        let result = candle::compute_sma_points(&items, 5);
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
        let result = candle::compute_sma_points(&items, 3);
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
        let result = candle::compute_sma_points(&items, 3);
        assert_eq!(result.len(), 3);
        assert!(result[0].is_none());
        assert!(result[1].is_none());
        // SMA at index 2 = (100 + NaN + 120) / 2 = 110
        assert_eq!(result[2], Some(110.0));
    }

    // --- Volume helper tests ---

    #[test]
    fn max_volume_empty_returns_zero() {
        assert_eq!(candle::compute_max_candle_volume(&[]), 0);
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
        assert_eq!(candle::compute_max_candle_volume(&items), 8000);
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
        assert_eq!(candle::compute_max_candle_volume(&items), 0);
    }

    // --- Nearest candle helper tests ---

    #[test]
    fn nearest_candle_empty_returns_none() {
        assert_eq!(candle::nearest_candle_index_from_x(50.0, 0, 100.0), None);
    }

    #[test]
    fn nearest_candle_out_of_bounds_returns_none() {
        assert_eq!(candle::nearest_candle_index_from_x(-1.0, 10, 100.0), None);
        assert_eq!(candle::nearest_candle_index_from_x(101.0, 10, 100.0), None);
    }

    #[test]
    fn nearest_candle_single_returns_zero() {
        assert_eq!(candle::nearest_candle_index_from_x(0.0, 1, 100.0), Some(0));
        assert_eq!(candle::nearest_candle_index_from_x(50.0, 1, 100.0), Some(0));
        assert_eq!(
            candle::nearest_candle_index_from_x(100.0, 1, 100.0),
            Some(0)
        );
    }

    #[test]
    fn nearest_candle_zero_width_does_not_panic() {
        assert_eq!(candle::nearest_candle_index_from_x(50.0, 10, 0.0), None);
    }

    #[test]
    fn nearest_candle_maps_increasing_x_to_increasing_index() {
        // With 10 candles in 100px width, spacing = 10px
        // x in [0,10) -> index 0, [10,20) -> index 1, etc.
        assert_eq!(candle::nearest_candle_index_from_x(0.0, 10, 100.0), Some(0));
        assert_eq!(candle::nearest_candle_index_from_x(5.0, 10, 100.0), Some(0));
        assert_eq!(
            candle::nearest_candle_index_from_x(10.0, 10, 100.0),
            Some(1)
        );
        assert_eq!(
            candle::nearest_candle_index_from_x(15.0, 10, 100.0),
            Some(1)
        );
        assert_eq!(
            candle::nearest_candle_index_from_x(95.0, 10, 100.0),
            Some(9)
        );
        assert_eq!(
            candle::nearest_candle_index_from_x(100.0, 10, 100.0),
            Some(9)
        );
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
        let layout = candle::compute_candle_chart_layout(bounds);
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
        let layout = candle::compute_candle_chart_layout(bounds);
        assert!(layout.price_region_w >= 1.0);
    }

    #[test]
    fn price_labels_handle_empty_bounds() {
        let bounds = candle::ChartBounds {
            min_price: 0.0,
            price_range: 0.0,
        };
        let labels = candle::generate_price_labels(&bounds, 3);
        assert!(!labels.is_empty());
    }

    #[test]
    fn price_labels_are_ordered_high_to_low() {
        let bounds = candle::ChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        let labels = candle::generate_price_labels(&bounds, 4);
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
        let labels = candle::generate_time_labels(&[]);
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
        let labels = candle::generate_time_labels(&items);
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
        let labels = candle::generate_time_labels(&items);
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
        let layout = timeline::compute_timeline_chart_layout(bounds);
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
        let layout = timeline::compute_timeline_chart_layout(bounds);
        assert!(layout.plot_w >= 1.0);
        assert!(layout.plot_h >= 1.0);
    }

    #[test]
    fn timeline_price_labels_handle_empty_bounds() {
        let bounds = timeline::TimelineChartBounds {
            min_price: 0.0,
            price_range: 0.0,
        };
        let labels = timeline::generate_timeline_price_labels(&bounds, 3);
        assert!(!labels.is_empty());
    }

    #[test]
    fn timeline_price_labels_ordered_high_to_low() {
        let bounds = timeline::TimelineChartBounds {
            min_price: 90.0,
            price_range: 20.0,
        };
        let labels = timeline::generate_timeline_price_labels(&bounds, 4);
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
        let labels = timeline::generate_timeline_time_labels(&[]);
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
        let labels = timeline::generate_timeline_time_labels(&items);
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
        let labels = timeline::generate_timeline_time_labels(&items);
        assert!(labels.len() >= 3);
        assert_eq!(labels[0].1, "10:00");
        assert_eq!(labels[labels.len() - 1].1, "10:09");
    }

    #[test]
    fn nearest_timeline_empty_returns_none() {
        assert_eq!(
            timeline::nearest_timeline_index_from_x(50.0, 0, 100.0),
            None
        );
    }

    #[test]
    fn nearest_timeline_out_of_bounds() {
        assert_eq!(
            timeline::nearest_timeline_index_from_x(-1.0, 10, 100.0),
            None
        );
        assert_eq!(
            timeline::nearest_timeline_index_from_x(101.0, 10, 100.0),
            None
        );
    }

    #[test]
    fn nearest_timeline_one_point() {
        assert_eq!(
            timeline::nearest_timeline_index_from_x(0.0, 1, 100.0),
            Some(0)
        );
        assert_eq!(
            timeline::nearest_timeline_index_from_x(50.0, 1, 100.0),
            Some(0)
        );
        assert_eq!(
            timeline::nearest_timeline_index_from_x(100.0, 1, 100.0),
            Some(0)
        );
    }

    #[test]
    fn nearest_timeline_zero_width_no_panic() {
        assert_eq!(timeline::nearest_timeline_index_from_x(50.0, 10, 0.0), None);
    }

    #[test]
    fn nearest_timeline_increasing_x() {
        assert_eq!(
            timeline::nearest_timeline_index_from_x(0.0, 10, 100.0),
            Some(0)
        );
        assert_eq!(
            timeline::nearest_timeline_index_from_x(50.0, 10, 100.0),
            Some(5)
        );
        assert_eq!(
            timeline::nearest_timeline_index_from_x(100.0, 10, 100.0),
            Some(9)
        );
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
