use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};

use moo::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcEvent, IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, MarketDataFeed, Security,
};

const REQUEST_ID_SUBSCRIBE_EVENTS: u64 = 3001;
const REQUEST_ID_ENSURE_BASE: u64 = 4000;
const REQUEST_ID_CANDLE_BASE: u64 = 5000;
#[path = "ipc_live_timeline.rs"]
mod ipc_live_timeline;
use ipc_live_timeline::build_watch_timeline_request;
const LIVE_RECONNECT_DELAY: Duration = Duration::from_millis(250);
const LIVE_RECONNECT_SLEEP_SLICE: Duration = Duration::from_millis(25);

#[derive(Clone)]
struct LiveSubscriptionPlan {
    watchlist: Vec<Security>,
    independent: Vec<Security>,
    timeline: Vec<Security>,
    candle_symbols: Vec<Security>,
    /// Selected-symbol-first (BUGFIX-B05): the selected row's quote/timeline
    /// interest is registered before the rest of the watchlist.
    priority: Option<Security>,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum TuiLiveUpdate {
    Connected,
    Reconnecting(String),
    Event(IpcEvent),
    InitialSymbolView(moo::SymbolView),

    Error(String),
}

#[derive(Debug)]
pub struct TuiLiveUpdates {
    generation: u64,
    rx: mpsc::Receiver<TuiLiveUpdate>,
    #[cfg(any(test, feature = "integration-test-support"))]
    // Test-probe instrumentation: written by the live-forwarding task, read
    // only through `forwarded_count()` from probe/test paths.
    #[cfg_attr(not(test), allow(dead_code))]
    forwarded: Arc<std::sync::atomic::AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TuiLiveUpdates {
    #[cfg(any(test, feature = "integration-test-support"))]
    pub(crate) fn from_event_receiver(
        generation: u64,
        mut events: tokio::sync::broadcast::Receiver<moo::IpcEvent>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let forwarded = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let forwarded_task = Arc::clone(&forwarded);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                while !thread_stop.load(Ordering::Relaxed) {
                    match events.recv().await {
                        Ok(event) => {
                            if is_legacy_timeline_event(&event) {
                                continue;
                            }
                            if tx.send(TuiLiveUpdate::Event(event)).is_err() {
                                break;
                            }
                            forwarded_task.fetch_add(1, std::sync::atomic::Ordering::Release);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
        });
        Self {
            generation,
            rx,
            #[cfg(any(test, feature = "integration-test-support"))]
            forwarded,
            stop,
            handle: Some(handle),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn try_recv(&self) -> Result<TuiLiveUpdate, mpsc::TryRecvError> {
        self.rx.try_recv()
    }

    #[cfg(any(test, feature = "integration-test-support"))]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn forwarded_count(&self) -> usize {
        self.forwarded.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl Drop for TuiLiveUpdates {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub fn start_live_watchlist_updates(
    socket_path: String,
    codec: JsonIpcCodec,
    session_generation: u64,
    quote_securities: Vec<Security>,
    diag_path: String,
) -> TuiLiveUpdates {
    start_live_watchlist_updates_with_timeline(
        socket_path,
        codec,
        session_generation,
        quote_securities,
        None,
        diag_path,
    )
}

pub fn start_live_watchlist_updates_with_timeline(
    socket_path: String,
    codec: JsonIpcCodec,
    session_generation: u64,
    quote_securities: Vec<Security>,
    timeline_symbol: Option<Security>,
    diag_path: String,
) -> TuiLiveUpdates {
    start_live_watchlist_updates_with_timeline_and_independent(
        socket_path,
        codec,
        session_generation,
        quote_securities,
        Vec::new(),
        timeline_symbol.map(|symbol| vec![symbol]),
        diag_path,
    )
}

pub fn start_live_watchlist_updates_with_timeline_and_independent(
    socket_path: String,
    codec: JsonIpcCodec,
    session_generation: u64,
    quote_securities: Vec<Security>,
    independent_securities: Vec<Security>,
    timeline_symbols: Option<Vec<Security>>,
    diag_path: String,
) -> TuiLiveUpdates {
    start_live_plan(
        socket_path,
        codec,
        session_generation,
        quote_securities,
        independent_securities,
        timeline_symbols.unwrap_or_default(),
        Vec::new(),
        None,
        diag_path,
    )
}

/// Selected-symbol-first variant (BUGFIX-B05): `priority` registers its
/// quote/timeline interest before every other symbol.
#[allow(clippy::too_many_arguments)]
pub fn start_live_plan(
    socket_path: String,
    codec: JsonIpcCodec,
    session_generation: u64,
    quote_securities: Vec<Security>,
    independent_securities: Vec<Security>,
    timeline_symbols: Vec<Security>,
    candle_symbols: Vec<Security>,
    priority: Option<Security>,
    diag_path: String,
) -> TuiLiveUpdates {
    let (tx, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(err) => {
                let _ = tx.send(TuiLiveUpdate::Error(format!(
                    "live IPC runtime init failed: {err}"
                )));
                return;
            }
        };
        runtime.block_on(async move {
            live_watchlist_reconnect_loop(
                socket_path,
                codec,
                LiveSubscriptionPlan {
                    watchlist: quote_securities,
                    independent: independent_securities,
                    timeline: timeline_symbols,
                    candle_symbols,
                    priority,
                },
                session_generation,
                diag_path,
                tx,
                thread_stop,
            )
            .await;
        });
    });
    TuiLiveUpdates {
        generation: session_generation,
        rx,
        #[cfg(any(test, feature = "integration-test-support"))]
        forwarded: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        stop,
        handle: Some(handle),
    }
}

#[allow(clippy::too_many_arguments)]
async fn live_watchlist_reconnect_loop(
    socket_path: String,
    codec: JsonIpcCodec,
    plan: LiveSubscriptionPlan,
    session_generation: u64,
    diag_path: String,
    tx: mpsc::Sender<TuiLiveUpdate>,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::Relaxed) {
        match live_watchlist_update_loop(
            socket_path.clone(),
            codec,
            plan.clone(),
            session_generation,
            diag_path.clone(),
            tx.clone(),
            Arc::clone(&stop),
        )
        .await
        {
            Ok(()) if stop.load(Ordering::Relaxed) => return,
            Ok(()) => {
                tracing::warn!(
                    target: "watchlist_source_trace",
                    stage = "live_loop_exited",
                    reason = "session_ended",
                    "WATCHLIST_SUBSCRIPTION_REQUEST"
                );
                if tx
                    .send(TuiLiveUpdate::Reconnecting(
                        "live IPC session ended; reconnecting".to_string(),
                    ))
                    .is_err()
                {
                    return;
                }
            }
            Err(err) => {
                tracing::warn!(
                    target: "watchlist_source_trace",
                    stage = "live_loop_exited",
                    reason = %err,
                    "WATCHLIST_SUBSCRIPTION_REQUEST"
                );
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if tx.send(TuiLiveUpdate::Reconnecting(err)).is_err() {
                    return;
                }
            }
        }
        wait_before_reconnect(&stop).await;
    }
}

async fn wait_before_reconnect(stop: &AtomicBool) {
    let mut slept = Duration::ZERO;
    while slept < LIVE_RECONNECT_DELAY && !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(LIVE_RECONNECT_SLEEP_SLICE).await;
        slept += LIVE_RECONNECT_SLEEP_SLICE;
    }
}

async fn live_watchlist_update_loop(
    socket_path: String,
    codec: JsonIpcCodec,
    plan: LiveSubscriptionPlan,
    session_generation: u64,
    _diag_path: String,
    tx: mpsc::Sender<TuiLiveUpdate>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    use tokio::net::UnixStream;

    let attach_id = format!("tui-{}-{}", std::process::id(), session_generation);
    tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, socket = %socket_path, "TUI_DAEMON_ATTACH_BEGIN");
    let stream = UnixStream::connect(&socket_path)
        .await
        .map_err(|err| format!("cannot connect live IPC to daemon at {socket_path}: {err}."))?;
    let (mut reader, mut writer) = stream.into_split();
    tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, "TUI_DAEMON_CONNECTED");

    write_request(&mut writer, &codec, build_subscribe_events_request()).await?;
    tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, "TUI_SUBSCRIBE_EVENTS_SENT");
    expect_events_subscribed(&mut reader, &codec).await?;
    tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, "TUI_SUBSCRIBER_CREATED");
    crate::tui::startup_trace::emit(
        "event_capabilities_accepted",
        Some(session_generation),
        None,
        None,
    );

    let mut request_securities = plan.watchlist.clone();
    for security in plan.independent {
        if !request_securities.contains(&security) {
            request_securities.push(security);
        }
    }
    // BUGFIX-B05 selected-symbol-first: the selected row's quote + timeline
    // interest is registered before every other symbol so its chart is not
    // blocked by the rest of the watchlist handshake.
    prioritize_selected(&mut request_securities, plan.priority.as_ref());
    tracing::info!(
        target: "watchlist_source_trace",
        stage = "subscription_intent",
        owner = "Watchlist",
        watchlist_members = ?plan.watchlist
            .iter()
            .map(moo::api::helpers::format_symbol)
            .collect::<Vec<_>>(),
        timeline_symbols = ?plan.timeline.iter().map(moo::api::helpers::format_symbol).collect::<Vec<_>>(),
        "WATCHLIST_SOURCE_STAGE"
    );
    for (index, security) in request_securities.iter().cloned().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        // BUGFIX-B05 milestone: the selected symbol's quote interest is
        // registered first (index 0 is the priority symbol when set).
        if plan.priority.as_ref() == Some(&security) {
            crate::tui::startup_trace::emit(
                "selected_quote_interest_ready",
                Some(session_generation),
                Some(&security),
                None,
            );
        }
        tracing::info!(
            target: "watchlist_source_trace",
            stage = "emitted_request",
            request_kind = "EnsureSymbolFeeds",
            owner = if plan.watchlist.contains(&security) { "Watchlist" } else { "IndependentFeature" },
            symbol = %moo::api::helpers::format_symbol(&security),
            in_active_group = plan.watchlist.contains(&security),
            "WATCHLIST_SUBSCRIPTION_REQUEST"
        );
        write_request(
            &mut writer,
            &codec,
            build_ensure_basic_quote_request(security.clone(), index),
        )
        .await?;
        let (maybe_view, buffered_events) = expect_symbol_feeds_ack(&mut reader, &codec).await?;
        // Forward any buffered events that arrived during the EnsureSymbolFeeds handshake
        for event in buffered_events {
            let _ = tx.send(TuiLiveUpdate::Event(event));
        }
        if let Some(view) = maybe_view {
            let _ = tx.send(TuiLiveUpdate::InitialSymbolView(view));
        }
        if plan.timeline.iter().any(|timeline| timeline == &security) {
            crate::tui::startup_trace::emit(
                if plan.priority.as_ref() == Some(&security) {
                    "selected_timeline_interest_ready"
                } else {
                    "timeline_interest_requested"
                },
                Some(session_generation),
                Some(&security),
                None,
            );
            tracing::info!(
                target: "watchlist_source_trace",
                stage = "emitted_request",
                request_kind = "WatchTimeline",
                owner = "Timeline",
                symbol = %moo::api::helpers::format_symbol(&security),
                in_active_group = plan.watchlist.contains(&security),
                "WATCHLIST_SUBSCRIPTION_REQUEST"
            );
            let timeline_request = build_watch_timeline_request(security.clone(), index);
            tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, symbol = %moo::api::helpers::format_symbol(&security), "TUI_TIMELINE_INTEREST_SENT");
            tracing::info!(
                target: "timeline_evidence",
                request_id = ?match &timeline_request {
                    IpcRequest::WatchTimeline { request_id, .. } => *request_id,
                    _ => None,
                },
                symbol = %moo::api::helpers::format_symbol(&security),
                request_kind = "WatchTimeline",
                session_generation,
                "TIMELINE_TUI_REQUEST_SEND"
            );
            write_request(&mut writer, &codec, timeline_request).await?;
        }
    }
    // Send chart leases without waiting for their acknowledgements. The live
    // socket must become event-driven immediately; waiting for four Min3
    // history/bootstrap acks here starves quote, Timeline, and RS delivery.
    for (index, security) in plan.candle_symbols.iter().cloned().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        tracing::info!(
            target = "live.runtime",
            stage = "candle_resource_request",
            symbol = %moo::api::helpers::format_symbol(&security),
            period = ?moo::KlinePeriod::Min3,
            "live.runtime.resource_plan"
        );
        write_request(
            &mut writer,
            &codec,
            build_ensure_candle_request(security, index),
        )
        .await?;
    }
    let _ = tx.send(TuiLiveUpdate::Connected);
    crate::tui::startup_trace::milestone("LIVE_CONNECTED");

    // Keep the write half alive for the whole session: dropping it issues
    // shutdown(SHUT_WR), which EOFs the daemon's reader and closes the
    // session ~1s later, forcing the live loop to reconnect and re-run the
    // entire subscription handshake (BUGFIX-B05 root cause of slow first
    // quote).  The tokio reactor only registers EPOLLOUT while a write is
    // pending, so an idle writer does not spin.
    let _idle_writer = writer;

    while !stop.load(Ordering::Relaxed) {
        match tokio::time::timeout(
            Duration::from_millis(250),
            read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN),
        )
        .await
        {
            Ok(Ok(bytes)) => match codec.decode(&bytes).map_err(|err| err.to_string())? {
                IpcMessage::Event(event) => {
                    tracing::debug!(target = "live.runtime", stage = "event_received", event_kind = ?ipc_event_kind(&event), "live.runtime.event");
                    // Drop legacy (non-keyed) timeline events: the TUI data
                    // adapter only processes ByKey variants.  Dropping them
                    // here avoids the channel send, pattern match, and
                    // conversion overhead in the main thread.
                    if is_legacy_timeline_event(&event) {
                        continue;
                    }
                    moo::timeline_handoff_trace::event(&event, "tui_ipc_receive");
                    moo::timeline_handoff_trace::event(&event, "TUI_TIMELINE_RECEIVE");
                    if matches!(
                        event,
                        IpcEvent::TimelineSnapshotUpdatedByKey(_)
                            | IpcEvent::TimelineReplacementByKey(_)
                    ) {
                        tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, "TUI_TIMELINE_SNAPSHOT_RECEIVED");
                        tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, "TUI_TIMELINE_SNAPSHOT_ACCEPTED");
                    }
                    tracing::info!(target: "timeline_evidence", event = ?event, "TIMELINE_TUI_EVENT_RECEIVED");
                    if std::env::var("MOO_TRACE_CANDLES")
                        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                    {
                        if let IpcEvent::CanonicalCandleSnapshot(snapshot) = &event {
                            tracing::info!(target = "candle.runtime", stage = "ipc_receipt", symbol = %moo::api::helpers::format_symbol(&snapshot.symbol), chart_generation = snapshot.generation, revision = snapshot.revision, candle_count = snapshot.candles.len(), status = ?snapshot.status, "candle.runtime.ipc_receipt");
                        }
                    }
                    if tx.send(TuiLiveUpdate::Event(event)).is_err() {
                        return Ok(());
                    }
                }
                IpcMessage::Response(response) => match response {
                    IpcResponse::SymbolFeedsAck { view, .. } => {
                        let _ = tx.send(TuiLiveUpdate::InitialSymbolView(view));
                    }
                    IpcResponse::ConnectionError { message } => {
                        return Err(format!("live IPC connection error: {message}"));
                    }
                    _ => {}
                },
                IpcMessage::Request(request) => {
                    return Err(format!(
                        "unexpected live IPC request from daemon: {request:?}"
                    ));
                }
            },
            Ok(Err(err)) => return Err(format!("live IPC read error: {err}")),
            Err(_) => continue,
        }
    }

    tracing::info!(target: "tui_attach_trace", attach_id = %attach_id, "TUI_DAEMON_ATTACH_COMPLETE");
    Ok(())
}

async fn write_request<W>(
    writer: &mut W,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    let bytes = codec
        .encode(&IpcMessage::Request(request))
        .map_err(|err| format!("live IPC encode error: {err}"))?;
    write_framed_message(writer, &bytes)
        .await
        .map_err(|err| format!("live IPC write error: {err}"))
}

async fn read_live_message<R>(reader: &mut R, codec: &JsonIpcCodec) -> Result<IpcMessage, String>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let bytes = read_framed_message(reader, DEFAULT_MAX_FRAME_LEN)
        .await
        .map_err(|err| format!("live IPC read error: {err}"))?;
    codec
        .decode(&bytes)
        .map_err(|err| format!("live IPC decode error: {err}"))
}

async fn expect_events_subscribed<R>(reader: &mut R, codec: &JsonIpcCodec) -> Result<(), String>
where
    R: tokio::io::AsyncRead + Unpin,
{
    match read_live_message(reader, codec).await? {
        IpcMessage::Response(IpcResponse::EventsSubscribed { .. }) => Ok(()),
        IpcMessage::Response(IpcResponse::EventsSubscribedWithCapabilities { .. }) => Ok(()),
        IpcMessage::Response(other) => {
            Err(format!("unexpected SubscribeEvents response: {other:?}"))
        }
        IpcMessage::Event(_) => Err("unexpected event before SubscribeEvents ack".to_string()),
        IpcMessage::Request(request) => Err(format!(
            "unexpected request before SubscribeEvents ack: {request:?}"
        )),
    }
}

async fn expect_symbol_feeds_ack<R>(
    reader: &mut R,
    codec: &JsonIpcCodec,
) -> Result<(Option<moo::SymbolView>, Vec<IpcEvent>), String>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut buffered_events = Vec::new();
    loop {
        match read_live_message(reader, codec).await? {
            IpcMessage::Response(IpcResponse::SymbolFeedsAck { view, .. }) => {
                return Ok((Some(view), buffered_events));
            }
            IpcMessage::Response(IpcResponse::SymbolViewError { message, .. }) => {
                return Err(format!("EnsureSymbolFeeds failed: {message}"));
            }
            IpcMessage::Response(IpcResponse::ConnectionError { message }) => {
                return Err(format!("live IPC connection error: {message}"));
            }
            IpcMessage::Response(_) => continue,
            IpcMessage::Event(event) => match event {
                IpcEvent::SymbolViewUpdated(view) => {
                    tracing::debug!(
                        target: "ipc_handshake_diag",
                        buffer_count = buffered_events.len(),
                        buffer_event_kinds = ?buffered_event_kinds(&buffered_events),
                        return_event = "SymbolViewUpdated",
                        discarded_event_count = 0usize,
                        "IPC_HANDSHAKE_EARLY_RETURN_BUFFER_PRESERVED"
                    );
                    return Ok((Some(view), buffered_events));
                }
                _ => {
                    let event_kind = ipc_event_kind(&event);
                    buffered_events.push(event);
                    tracing::debug!(
                        target: "ipc_handshake_diag",
                        buffer_count = buffered_events.len(),
                        event_kind,
                        "IPC_HANDSHAKE_BUFFERED_EVENT"
                    );
                    continue;
                }
            },

            IpcMessage::Request(request) => {
                return Err(format!(
                    "unexpected live IPC request from daemon: {request:?}"
                ));
            }
        }
    }
}

fn is_legacy_timeline_event(event: &IpcEvent) -> bool {
    matches!(
        event,
        IpcEvent::TimelineSnapshotUpdated(_)
            | IpcEvent::TimelineReplacement(_)
            | IpcEvent::TimelineStatus(_)
            | IpcEvent::TimelineResetRequired(_)
    )
}

fn ipc_event_kind(event: &IpcEvent) -> &'static str {
    match event {
        IpcEvent::StatusChanged(_) => "StatusChanged",
        IpcEvent::SymbolViewUpdated(_) => "SymbolViewUpdated",
        IpcEvent::OrderBookViewUpdated(_) => "OrderBookViewUpdated",
        IpcEvent::TickerViewUpdated(_) => "TickerViewUpdated",
        IpcEvent::CandlesViewUpdated(_) => "CandlesViewUpdated",
        IpcEvent::CanonicalCandleSnapshot(_) => "CanonicalCandleSnapshot",
        IpcEvent::CanonicalCandleUpdate(_) => "CanonicalCandleUpdate",
        IpcEvent::TimelineViewUpdated(_) => "TimelineViewUpdated",
        IpcEvent::TimelineSnapshotUpdated(_) => "TimelineSnapshotUpdated",
        IpcEvent::TimelineReplacement(_) => "TimelineReplacement",
        IpcEvent::TimelineStatus(_) => "TimelineStatus",
        IpcEvent::TimelineResetRequired(_) => "TimelineResetRequired",
        IpcEvent::TimelineSnapshotUpdatedByKey(_) => "TimelineSnapshotUpdatedByKey",
        IpcEvent::TimelineReplacementByKey(_) => "TimelineReplacementByKey",
        IpcEvent::TimelineStatusByKey(_) => "TimelineStatusByKey",
        IpcEvent::TimelineResetRequiredByKey(_) => "TimelineResetRequiredByKey",
        IpcEvent::Heartbeat { .. } => "Heartbeat",
    }
}

fn buffered_event_kinds(events: &[IpcEvent]) -> Vec<&'static str> {
    events.iter().map(ipc_event_kind).collect()
}

pub fn build_subscribe_events_request() -> IpcRequest {
    IpcRequest::SubscribeEventsWithCapabilities {
        request_id: Some(REQUEST_ID_SUBSCRIBE_EVENTS),
        event_capabilities: vec![moo::IpcEventCapability::TimelineByKey],
    }
}

pub fn build_ensure_candle_request(security: Security, index: usize) -> IpcRequest {
    IpcRequest::EnsureSymbolFeeds {
        request_id: Some(REQUEST_ID_CANDLE_BASE + index as u64),
        symbol: security,
        feeds: vec![moo::MarketDataFeed::Kline {
            period: moo::KlinePeriod::Min3,
        }],
    }
}

pub fn build_ensure_basic_quote_request(security: Security, index: usize) -> IpcRequest {
    IpcRequest::EnsureSymbolFeeds {
        request_id: Some(REQUEST_ID_ENSURE_BASE + index as u64),
        symbol: security,
        feeds: vec![MarketDataFeed::BasicQuote],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::{
        FeedDataStatus, SymbolDisplay, SymbolFeedStatus, SymbolView, TimelinePointView,
        TimelineView,
    };
    use tokio::io::DuplexStream;

    fn symbol_view(symbol: Security) -> SymbolView {
        SymbolView {
            display: SymbolDisplay {
                market: "US".into(),
                code: symbol.code.clone(),
                name: Some(symbol.code.clone()),
                label: format!("US.{}", symbol.code),
            },
            symbol,
            quote: None,
            feed_status: SymbolFeedStatus {
                basic_quote: FeedDataStatus::Live,
                order_book: FeedDataStatus::NotRequested,
                ticker: FeedDataStatus::NotRequested,
                timeline: FeedDataStatus::SubscribedNoData,
                kline: Vec::new(),
            },
            freshness: None,
            warnings: Vec::new(),
            rolling_3m_pct: None,
        }
    }

    fn timeline_event(symbol: Security) -> IpcEvent {
        IpcEvent::TimelineViewUpdated(TimelineView {
            symbol,
            items: vec![TimelinePointView {
                time: "2026-07-27 09:31:00".into(),
                price: "100.0".into(),
                volume: None,
                avg_price: None,
                previous_close: None,
            }],
            freshness: None,
            status: FeedDataStatus::Live,
            session: None,
        })
    }

    async fn write_sequence(mut writer: DuplexStream, messages: Vec<IpcMessage>) {
        let codec = JsonIpcCodec;
        for message in messages {
            let bytes = codec.encode(&message).unwrap();
            write_framed_message(&mut writer, &bytes).await.unwrap();
        }
    }

    #[tokio::test]
    async fn timeline_before_symbol_view_is_reported_as_discarded_buffer() {
        let symbol = Security::new(moo::Market::Us, "PATH");
        let (writer, mut reader) = tokio::io::duplex(16 * 1024);
        let timeline = timeline_event(symbol.clone());
        tokio::spawn(write_sequence(
            writer,
            vec![
                IpcMessage::Event(timeline),
                IpcMessage::Event(IpcEvent::SymbolViewUpdated(symbol_view(symbol.clone()))),
                IpcMessage::Response(IpcResponse::SymbolFeedsAck {
                    request_id: None,
                    symbol,
                    feeds: vec![MarketDataFeed::Timeline],
                    view: symbol_view(Security::new(moo::Market::Us, "PATH")),
                }),
            ],
        ));

        let (Some(view), buffered) = expect_symbol_feeds_ack(&mut reader, &JsonIpcCodec)
            .await
            .unwrap()
        else {
            panic!("expected SymbolViewUpdated");
        };
        assert_eq!(view.symbol.code, "PATH");
        assert_eq!(buffered.len(), 1);
        assert!(matches!(buffered[0], IpcEvent::TimelineViewUpdated(_)));
    }

    #[tokio::test]
    async fn two_timeline_events_preserve_order_and_identity() {
        let a = Security::new(moo::Market::Us, "A");
        let b = Security::new(moo::Market::Us, "B");
        let (writer, mut reader) = tokio::io::duplex(16 * 1024);
        tokio::spawn(write_sequence(
            writer,
            vec![
                IpcMessage::Event(timeline_event(a.clone())),
                IpcMessage::Event(timeline_event(b.clone())),
                IpcMessage::Event(IpcEvent::SymbolViewUpdated(symbol_view(a.clone()))),
            ],
        ));
        let (_, buffered) = expect_symbol_feeds_ack(&mut reader, &JsonIpcCodec)
            .await
            .unwrap();
        let symbols: Vec<_> = buffered
            .iter()
            .filter_map(|event| match event {
                IpcEvent::TimelineViewUpdated(view) => Some(view.symbol.code.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(symbols, ["A", "B"]);
    }

    #[tokio::test]
    async fn symbol_view_before_timeline_also_returns_without_later_event() {
        let symbol = Security::new(moo::Market::Us, "PATH");
        let (writer, mut reader) = tokio::io::duplex(16 * 1024);
        tokio::spawn(write_sequence(
            writer,
            vec![
                IpcMessage::Event(IpcEvent::SymbolViewUpdated(symbol_view(symbol.clone()))),
                IpcMessage::Event(timeline_event(symbol.clone())),
                IpcMessage::Response(IpcResponse::SymbolFeedsAck {
                    request_id: None,
                    symbol: symbol.clone(),
                    feeds: vec![MarketDataFeed::Timeline],
                    view: symbol_view(symbol),
                }),
            ],
        ));

        let (_, buffered) = expect_symbol_feeds_ack(&mut reader, &JsonIpcCodec)
            .await
            .unwrap();
        assert!(buffered.is_empty());
    }

    #[tokio::test]
    async fn timeline_before_symbol_feeds_ack_retains_buffer() {
        let symbol = Security::new(moo::Market::Us, "PATH");
        let (writer, mut reader) = tokio::io::duplex(16 * 1024);
        tokio::spawn(write_sequence(
            writer,
            vec![
                IpcMessage::Event(timeline_event(symbol.clone())),
                IpcMessage::Response(IpcResponse::SymbolFeedsAck {
                    request_id: None,
                    symbol: symbol.clone(),
                    feeds: vec![MarketDataFeed::Timeline],
                    view: symbol_view(symbol),
                }),
            ],
        ));
        let (_, buffered) = expect_symbol_feeds_ack(&mut reader, &JsonIpcCodec)
            .await
            .unwrap();
        assert_eq!(buffered.len(), 1);
    }

    #[tokio::test]
    async fn non_timeline_event_is_preserved() {
        let symbol = Security::new(moo::Market::Us, "PATH");
        let (writer, mut reader) = tokio::io::duplex(16 * 1024);
        tokio::spawn(write_sequence(
            writer,
            vec![
                IpcMessage::Event(IpcEvent::Heartbeat { unix_ms: 42 }),
                IpcMessage::Event(IpcEvent::SymbolViewUpdated(symbol_view(symbol))),
            ],
        ));
        let (_, buffered) = expect_symbol_feeds_ack(&mut reader, &JsonIpcCodec)
            .await
            .unwrap();
        assert!(matches!(
            buffered.as_slice(),
            [IpcEvent::Heartbeat { unix_ms: 42 }]
        ));
    }
}

/// BUGFIX-B05: reorder the handshake list so the selected symbol is first.
fn prioritize_selected(request_securities: &mut Vec<Security>, priority: Option<&Security>) {
    if let Some(priority) = priority {
        if let Some(index) = request_securities.iter().position(|s| s == priority) {
            let selected = request_securities.remove(index);
            request_securities.insert(0, selected);
        }
    }
}

#[cfg(test)]
mod priority_tests {
    use super::*;
    use moo::Market;

    #[test]
    fn selected_symbol_load_is_prioritized() {
        let mut list = vec![
            Security::new(Market::Us, "HOOD"),
            Security::new(Market::Us, "GTLB"),
            Security::new(Market::Us, "ORCL"),
        ];
        let selected = Security::new(Market::Us, "GTLB");
        prioritize_selected(&mut list, Some(&selected));
        assert_eq!(
            list[0], selected,
            "selected symbol must be registered first"
        );
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn priority_not_in_list_is_noop() {
        let mut list = vec![Security::new(Market::Us, "HOOD")];
        prioritize_selected(&mut list, Some(&Security::new(Market::Us, "MISSING")));
        assert_eq!(list.len(), 1);
    }
}
