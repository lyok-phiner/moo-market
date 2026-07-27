use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};

use crate::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcEvent, IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, MarketDataFeed, Security,
};

const REQUEST_ID_SUBSCRIBE_EVENTS: u64 = 3001;
const REQUEST_ID_ENSURE_BASE: u64 = 4000;
const LIVE_RECONNECT_DELAY: Duration = Duration::from_millis(250);
const LIVE_RECONNECT_SLEEP_SLICE: Duration = Duration::from_millis(25);

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum TuiLiveUpdate {
    Connected,
    Reconnecting(String),
    Event(IpcEvent),
    InitialSymbolView(crate::SymbolView),

    Error(String),
}

#[derive(Debug)]
pub struct TuiLiveUpdates {
    generation: u64,
    rx: mpsc::Receiver<TuiLiveUpdate>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TuiLiveUpdates {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn try_recv(&self) -> Result<TuiLiveUpdate, mpsc::TryRecvError> {
        self.rx.try_recv()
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
                quote_securities,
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
        stop,
        handle: Some(handle),
    }
}

#[allow(clippy::too_many_arguments)]
async fn live_watchlist_reconnect_loop(
    socket_path: String,
    codec: JsonIpcCodec,
    quote_securities: Vec<Security>,
    diag_path: String,
    tx: mpsc::Sender<TuiLiveUpdate>,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::Relaxed) {
        match live_watchlist_update_loop(
            socket_path.clone(),
            codec,
            quote_securities.clone(),
            diag_path.clone(),
            tx.clone(),
            Arc::clone(&stop),
        )
        .await
        {
            Ok(()) if stop.load(Ordering::Relaxed) => return,
            Ok(()) => {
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
    quote_securities: Vec<Security>,
    _diag_path: String,
    tx: mpsc::Sender<TuiLiveUpdate>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    use tokio::net::UnixStream;

    let stream = UnixStream::connect(&socket_path)
        .await
        .map_err(|err| format!("cannot connect live IPC to daemon at {socket_path}: {err}."))?;
    let (mut reader, mut writer) = stream.into_split();

    write_request(&mut writer, &codec, build_subscribe_events_request()).await?;
    expect_events_subscribed(&mut reader, &codec).await?;

    for (index, security) in quote_securities.into_iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        // Request both BasicQuote and Timeline feeds for chart rendering
        write_request(
            &mut writer,
            &codec,
            build_ensure_chart_feeds_request(security, index),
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
    }
    let _ = tx.send(TuiLiveUpdate::Connected);

    while !stop.load(Ordering::Relaxed) {
        match tokio::time::timeout(
            Duration::from_millis(250),
            read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN),
        )
        .await
        {
            Ok(Ok(bytes)) => match codec.decode(&bytes).map_err(|err| err.to_string())? {
                IpcMessage::Event(event) => {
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
) -> Result<(Option<crate::SymbolView>, Vec<IpcEvent>), String>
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
                    // Discard buffered events (they have timestamps before this view)
                    return Ok((Some(view), Vec::new()));
                }
                _ => {
                    // Buffer unrecognized events (e.g. TimelineViewUpdated)
                    // that arrived during the handshake phase
                    buffered_events.push(event);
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

pub fn build_subscribe_events_request() -> IpcRequest {
    IpcRequest::SubscribeEvents {
        request_id: Some(REQUEST_ID_SUBSCRIBE_EVENTS),
    }
}

pub fn build_ensure_basic_quote_request(security: Security, index: usize) -> IpcRequest {
    IpcRequest::EnsureSymbolFeeds {
        request_id: Some(REQUEST_ID_ENSURE_BASE + index as u64),
        symbol: security,
        feeds: vec![MarketDataFeed::BasicQuote],
    }
}

/// Build an EnsureSymbolFeeds request that includes both BasicQuote and Timeline feeds.
/// Timeline is required for intraday chart rendering.
pub fn build_ensure_chart_feeds_request(security: Security, index: usize) -> IpcRequest {
    IpcRequest::EnsureSymbolFeeds {
        request_id: Some(REQUEST_ID_ENSURE_BASE + index as u64),
        symbol: security,
        feeds: vec![MarketDataFeed::BasicQuote, MarketDataFeed::Timeline],
    }
}
