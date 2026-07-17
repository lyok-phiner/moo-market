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
    KlineHistory(Vec<crate::ipc::KlineHistoryResult>),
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

#[allow(clippy::too_many_arguments)]
pub fn start_live_watchlist_updates(
    socket_path: String,
    codec: JsonIpcCodec,
    session_generation: u64,
    quote_securities: Vec<Security>,
    rs_securities: Vec<Security>,
    plan_benchmarks: std::collections::BTreeSet<Security>,
    benchmark: Security,
    plan_generation: u64,
    diag_path: String,
    skip_rs_ensure: bool,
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
                rs_securities,
                plan_benchmarks,
                benchmark,
                plan_generation,
                diag_path,
                tx,
                thread_stop,
                skip_rs_ensure,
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
    rs_securities: Vec<Security>,
    plan_benchmarks: std::collections::BTreeSet<Security>,
    benchmark: Security,
    plan_generation: u64,
    diag_path: String,
    tx: mpsc::Sender<TuiLiveUpdate>,
    stop: Arc<AtomicBool>,
    skip_rs_ensure: bool,
) {
    while !stop.load(Ordering::Relaxed) {
        match live_watchlist_update_loop(
            socket_path.clone(),
            codec,
            quote_securities.clone(),
            rs_securities.clone(),
            plan_benchmarks.clone(),
            benchmark.clone(),
            plan_generation,
            diag_path.clone(),
            tx.clone(),
            Arc::clone(&stop),
            skip_rs_ensure,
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

#[allow(clippy::too_many_arguments)]
async fn live_watchlist_update_loop(
    socket_path: String,
    codec: JsonIpcCodec,
    quote_securities: Vec<Security>,
    rs_securities: Vec<Security>,
    plan_benchmarks: std::collections::BTreeSet<Security>,
    benchmark: Security,
    _plan_generation: u64,
    diag_path: String,
    tx: mpsc::Sender<TuiLiveUpdate>,
    stop: Arc<AtomicBool>,
    skip_rs_ensure: bool,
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
        write_request(
            &mut writer,
            &codec,
            build_ensure_basic_quote_request(security, index),
        )
        .await?;
        if let Some(view) = expect_symbol_feeds_ack(&mut reader, &codec).await? {
            let _ = tx.send(TuiLiveUpdate::InitialSymbolView(view));
        }
    }
    // Build the real IPC payload and emit RequestIssued at the actual send
    // point (not synthetically from planner/retry code).
    // When skip_rs_ensure is true the payload identity hasn't changed;
    // suppress both the Ensure request and the RequestIssued diagnostic.
    if !skip_rs_ensure {
        let payload =
            build_ipc_payload_securities(rs_securities.clone(), &plan_benchmarks, &benchmark);
        {
            use std::io::Write;
            let path = &diag_path;
            if !path.is_empty() {
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                {
                    for sec in &payload {
                        let line = serde_json::json!({
                            "event": "RequestIssued",
                            "security": crate::api::helpers::format_symbol(sec),
                            "request_generation": _plan_generation,
                            "batch_id": _plan_generation,
                            "ipc_request_id": 5000,
                        })
                        .to_string();
                        let _ = writeln!(f, "{line}");
                    }
                    let _ = f.flush();
                }
            }
        }
        write_request(
            &mut writer,
            &codec,
            build_relative_strength_request(rs_securities, &plan_benchmarks, &benchmark),
        )
        .await?;
        if let Some(history) = expect_kline_history(&mut reader, &codec, &tx).await? {
            let _ = tx.send(TuiLiveUpdate::KlineHistory(history));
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
) -> Result<Option<crate::SymbolView>, String>
where
    R: tokio::io::AsyncRead + Unpin,
{
    loop {
        match read_live_message(reader, codec).await? {
            IpcMessage::Response(IpcResponse::SymbolFeedsAck { view, .. }) => {
                return Ok(Some(view));
            }
            IpcMessage::Response(IpcResponse::SymbolViewError { message, .. }) => {
                return Err(format!("EnsureSymbolFeeds failed: {message}"));
            }
            IpcMessage::Response(IpcResponse::ConnectionError { message }) => {
                return Err(format!("live IPC connection error: {message}"));
            }
            IpcMessage::Response(_) => continue,
            IpcMessage::Event(event) => match event {
                IpcEvent::SymbolViewUpdated(view) => return Ok(Some(view)),
                _ => continue,
            },
            IpcMessage::Request(request) => {
                return Err(format!(
                    "unexpected live IPC request from daemon: {request:?}"
                ));
            }
        }
    }
}

async fn expect_kline_history<R>(
    reader: &mut R,
    codec: &JsonIpcCodec,
    tx: &mpsc::Sender<TuiLiveUpdate>,
) -> Result<Option<Vec<crate::ipc::KlineHistoryResult>>, String>
where
    R: tokio::io::AsyncRead + Unpin,
{
    loop {
        match read_live_message(reader, codec).await? {
            IpcMessage::Response(IpcResponse::KlineHistory { results, .. }) => {
                return Ok(Some(results))
            }
            IpcMessage::Response(IpcResponse::ConnectionError { message }) => return Err(message),
            IpcMessage::Event(event) => {
                let _ = tx.send(TuiLiveUpdate::Event(event));
            }
            IpcMessage::Response(_) => continue,
            IpcMessage::Request(request) => {
                return Err(format!(
                    "unexpected request while awaiting KlineHistory: {request:?}"
                ))
            }
        }
    }
}

/// Build the canonical IPC payload securities set from subjects and plan
/// benchmarks.  Guarantees:
/// - canonical `Security` identity (preserves full market/code)
/// - stable deterministic ordering
/// - deduplicated
/// - default benchmark (QQQ) exactly once
/// - each plan benchmark exactly once
pub fn build_ipc_payload_securities(
    subjects: Vec<Security>,
    plan_benchmarks: &std::collections::BTreeSet<Security>,
    default_benchmark: &Security,
) -> Vec<Security> {
    let mut result: Vec<Security> = subjects;
    if !result.contains(default_benchmark) {
        result.push(default_benchmark.clone());
    }
    for bench in plan_benchmarks {
        if !result.contains(bench) {
            result.push(bench.clone());
        }
    }
    result.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    result.dedup();
    result
}

/// Hash the sorted, deduplicated securities list for idempotency.
pub fn hash_ensure_rs_payload(securities: &[Security]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for sec in securities {
        sec.hash(&mut hasher);
    }
    hasher.finish()
}

/// Build the `EnsureRelativeStrengthK1m` IPC request from subjects, plan
/// benchmarks, and the default benchmark.
pub fn build_relative_strength_request(
    subjects: Vec<Security>,
    plan_benchmarks: &std::collections::BTreeSet<Security>,
    default_benchmark: &Security,
) -> IpcRequest {
    let securities = build_ipc_payload_securities(subjects, plan_benchmarks, default_benchmark);
    IpcRequest::EnsureRelativeStrengthK1m {
        request_id: Some(5000),
        securities,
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
