// Phase 029: Iced GUI Interactive Symbol Selection
//
// Two-panel dashboard with clickable watchlist symbols.
// Clicking a symbol releases old feeds, ensures new feeds, and refreshes.
// Communicates only with daemon IPC. No OpenD access.

use iced::widget::{button, row, scrollable, text, Column};
use iced::Element;

use moo::{
    gui::{
        format_symbol, select_symbol, GuiBasicQuotePolicySummary, GuiConnectionState,
        GuiDashboardData, GuiEventDiagnostics, GuiFeedSummary, GuiKlinePolicySummary,
        GuiOrderBookPolicySummary, GuiQuoteStore, GuiStatusSummary, GuiTickerPolicySummary,
        GuiTimelinePolicySummary, GuiWatchlistSummary,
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
    /// The currently selected symbol's Security, tracked separately from the
    /// dashboard display data so we can detect changes on symbol click.
    currently_selected: Option<Security>,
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
            currently_selected: None,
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
                    dashboard.event_diag.subscribed = true;
                    state.connection = GuiConnectionState::Connected(Box::new(dashboard));
                }
                Err(err) => {
                    state.connection = GuiConnectionState::Error(err);
                }
            }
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
    let left = render_left_panel(
        &data.status,
        &data.basic_quote_policy,
        &data.order_book_policy,
        &data.ticker_policy,
        &data.kline_policy,
        &data.timeline_policy,
        &data.watchlist,
    );
    let right = render_right_panel(
        &data.selected_symbol,
        &data.feeds,
        &data.quote_store,
        &data.event_diag,
    );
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

fn render_right_panel<'a>(
    selected_symbol: &'a str,
    feeds: &'a GuiFeedSummary,
    quote_store: &'a GuiQuoteStore,
    event_diag: &'a GuiEventDiagnostics,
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

    // Event diagnostics
    col = col
        .push(text("Event Stream").size(14))
        .push(row_lab(
            "subscribed:",
            if event_diag.subscribed { "yes" } else { "no" },
        ))
        .push(row_lab(
            "events received:",
            event_diag.event_count.to_string(),
        ))
        .push(row_lab(
            "last event:",
            event_diag.last_event_type.as_deref().unwrap_or("none"),
        ))
        .push(row_lab(
            "last event time:",
            event_diag.last_event_time_secs.to_string(),
        ));

    // Live Quote Table
    col = col.push(text("Live Quotes").size(16));
    if quote_store.rows.is_empty() {
        col = col.push(
            text("No quotes yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        // Collect and sort rows
        let mut rows: Vec<&moo::gui::QuoteRowView> = quote_store.rows.values().collect();
        rows.sort_by_key(|r| r.label.clone());
        // Header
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

    // 1b. SubscribeEvents (once per connection)
    send_recv(
        socket_path,
        &codec,
        IpcRequest::SubscribeEvents {
            request_id: Some(1),
        },
    )
    .await?;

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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_security() -> Security {
        Security {
            market: moo::Market::Us,
            code: "AAPL".to_string(),
        }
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
}
