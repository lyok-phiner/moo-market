// Phase 028: Iced GUI Watchlist and Symbol Panel Foundation
//
// Two-panel dashboard: left = watchlist, right = selected symbol.
// Communicates only with daemon IPC. No OpenD access.

use iced::widget::{button, row, scrollable, text, Column};
use iced::Element;

use moo::{
    gui::{
        format_symbol, select_symbol, GuiConnectionState, GuiDashboardData, GuiFeedSummary,
        GuiStatusSummary, GuiWatchlistSummary,
    },
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
    DaemonStatus, IpcMessage, IpcRequest, IpcResponse, KlinePeriod, MarketDataFeed, Security,
    WatchlistView,
};

// ---------------------------------------------------------------------------
// Message
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Message {
    Connect,
    Refresh,
    IpcResult(Result<Box<IpcPayload>, String>),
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

#[derive(Debug, Clone)]
struct GuiApp {
    connection: GuiConnectionState,
    socket_path: String,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
}

impl Default for GuiApp {
    fn default() -> Self {
        Self {
            connection: GuiConnectionState::Disconnected,
            socket_path: std::env::var("MOO_IPC_SOCKET_PATH")
                .unwrap_or_else(|_| "/tmp/moo.sock".into()),
            kline_period: KlinePeriod::Min1,
            ticker_limit: 50,
            candle_limit: 100,
        }
    }
}

// ---------------------------------------------------------------------------
// Iced application
// ---------------------------------------------------------------------------

fn main() -> iced::Result {
    iced::application(boot, update, view).run()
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
        Message::IpcResult(result) => {
            match result {
                Ok(payload) => {
                    state.connection = GuiConnectionState::Connected(Box::new(build_dashboard(
                        &payload,
                        &state.socket_path,
                    )));
                }
                Err(err) => {
                    state.connection = GuiConnectionState::Error(err);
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
            col = col.push(render_dashboard(data));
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

fn render_dashboard<'a>(data: &'a GuiDashboardData) -> iced::widget::Row<'a, Message> {
    let left = render_left_panel(&data.status, &data.watchlist);
    let right = render_right_panel(&data.selected_symbol, &data.feeds);
    row![left, right].spacing(16).padding(4)
}

// ---------------------------------------------------------------------------
// Left panel: daemon status + watchlist
// ---------------------------------------------------------------------------

fn render_left_panel<'a>(
    status: &'a GuiStatusSummary,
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

    // Watchlist block
    col = col.push(text("Watchlist").size(16));
    col = col.push(row_lab("source:", wl.source.clone()));
    col = col.push(row_lab("groups:", wl.group_count.to_string()));
    col = col.push(row_lab("total symbols:", wl.total_symbols.to_string()));

    // Empty message
    if let Some(msg) = &wl.empty_message {
        col = col.push(text(msg).color(iced::Color::from_rgb(0.6, 0.6, 0.6)));
    }

    // Groups
    for g in &wl.groups {
        let header = if g.symbol_count == 0 {
            format!("  {} (0 symbols)", g.name)
        } else {
            format!("  {} ({} symbols)", g.name, g.symbol_count)
        };
        col = col.push(text(header).size(14));

        for sym in &g.symbols_preview {
            col = col.push(text(format!("    {sym}")).size(13));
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

fn render_right_panel<'a>(
    selected_symbol: &'a str,
    feeds: &'a GuiFeedSummary,
) -> Column<'a, Message> {
    let mut col = Column::new().spacing(4).width(400);

    col = col
        .push(text("Selected Symbol").size(16))
        .push(row_lab("symbol:", selected_symbol.to_string()));

    // Quote
    col = col
        .push(text("Basic Quote").size(14))
        .push(row_lab("status:", feeds.quote_status.clone()))
        .push(row_lab(
            "present:",
            if feeds.quote_present { "yes" } else { "no" },
        ));

    // Order book
    col = col
        .push(text("Order Book").size(14))
        .push(row_lab("status:", feeds.order_book_status.clone()))
        .push(row_lab("bids:", feeds.order_book_bids.to_string()))
        .push(row_lab("asks:", feeds.order_book_asks.to_string()));

    // Ticker
    col = col
        .push(text("Ticker").size(14))
        .push(row_lab("status:", feeds.ticker_status.clone()))
        .push(row_lab("items:", feeds.ticker_items.to_string()));

    // Candles
    col = col
        .push(text("Candles").size(14))
        .push(row_lab("status:", feeds.candles_status.clone()))
        .push(row_lab("period:", feeds.candles_period.clone()))
        .push(row_lab("items:", feeds.candles_items.to_string()));

    // Timeline
    col = col
        .push(text("Timeline").size(14))
        .push(row_lab("status:", feeds.timeline_status.clone()))
        .push(row_lab("items:", feeds.timeline_items.to_string()));

    col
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
// IPC data fetching (same pattern as Phase 027)
// ---------------------------------------------------------------------------

async fn fetch_all_data(
    socket_path: &str,
    kline_period: KlinePeriod,
    ticker_limit: usize,
    candle_limit: usize,
) -> Result<Box<IpcPayload>, String> {
    let codec = JsonIpcCodec;

    // 1. GetStatus
    let status_resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::GetStatus {
            request_id: Some(1),
        },
    )
    .await
    .map_err(|e| format!("GetStatus failed: {e}"))?;
    let status = match &status_resp {
        IpcResponse::Status { status, .. } => status.clone(),
        other => return Err(format!("unexpected status response: {other:?}")),
    };

    // 2. GetWatchlistView
    let wl_resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(2),
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistView failed: {e}"))?;
    let watchlist = match &wl_resp {
        IpcResponse::WatchlistView { view, .. } => view.clone(),
        other => return Err(format!("unexpected watchlist response: {other:?}")),
    };

    // 3. Select symbol
    let symbol = select_symbol(&watchlist);

    // 4. EnsureSymbolFeeds
    let feeds = vec![
        MarketDataFeed::BasicQuote,
        MarketDataFeed::OrderBook,
        MarketDataFeed::Ticker,
        MarketDataFeed::Kline {
            period: kline_period,
        },
        MarketDataFeed::Timeline,
    ];
    let ensure_resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::EnsureSymbolFeeds {
            request_id: Some(10),
            symbol: symbol.clone(),
            feeds,
        },
    )
    .await
    .map_err(|e| format!("EnsureSymbolFeeds failed: {e}"))?;
    match &ensure_resp {
        IpcResponse::SymbolFeedsAck { .. } => {}
        other => return Err(format!("unexpected ensure_feeds response: {other:?}")),
    }

    // 5. Collect all view data
    let sym_resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::GetSymbolView {
            request_id: Some(20),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetSymbolView failed: {e}"))?;

    let ob_resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::GetOrderBookView {
            request_id: Some(21),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetOrderBookView failed: {e}"))?;

    let ticker_resp = send_recv(
        socket_path,
        &codec,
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
        &codec,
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
        &codec,
        IpcRequest::GetTimelineView {
            request_id: Some(24),
            symbol: symbol.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetTimelineView failed: {e}"))?;

    // 6. ReleaseSymbolFeeds (best effort)
    let _ = send_recv(
        socket_path,
        &codec,
        IpcRequest::ReleaseSymbolFeeds {
            request_id: Some(30),
            symbol: symbol.clone(),
            feeds: vec![
                MarketDataFeed::BasicQuote,
                MarketDataFeed::OrderBook,
                MarketDataFeed::Ticker,
                MarketDataFeed::Kline {
                    period: kline_period,
                },
                MarketDataFeed::Timeline,
            ],
        },
    )
    .await;

    Ok(Box::new(IpcPayload {
        status,
        watchlist,
        selected_symbol: symbol,
        symbol_resp: Box::new(sym_resp),
        order_book_resp: Box::new(ob_resp),
        ticker_resp: Box::new(ticker_resp),
        candles_resp: Box::new(candles_resp),
        timeline_resp: Box::new(timeline_resp),
    }))
}

fn build_dashboard(payload: &IpcPayload, socket_path: &str) -> GuiDashboardData {
    let watchlist = GuiWatchlistSummary::from_watchlist_view(&payload.watchlist);
    let selected_symbol = format_symbol(&payload.selected_symbol);

    let feeds = build_feed_summary(payload);

    GuiDashboardData {
        socket_path: socket_path.to_string(),
        status: GuiStatusSummary {
            subscriber_count: payload.status.subscriber_count,
            subscription_count: payload.status.subscription_count,
            pending_unsubscribe_count: payload.status.pending_unsubscribe_count,
        },
        watchlist,
        selected_symbol,
        feeds,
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
    }
}
