use std::sync::atomic::{AtomicUsize, Ordering};
use std::{collections::HashSet, sync::Arc};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{mpsc, Mutex},
    task::JoinHandle,
};

use crate::ipc::handlers::handle_request;
use moo::{
    ipc::{
        read_framed_message_checked, write_framed_message, IpcCodec, IpcFrameReadError, IpcMessage,
        IpcRequest, IpcResponse, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
    IpcEventCapability, MooError,
};

use crate::daemon::{DaemonService, SubscriberId, SubscriptionKey};
use moo_subscription_runtime::SubscriptionControlCapability;

pub async fn serve_connection<S>(service: Arc<DaemonService>, stream: S) -> Result<(), MooError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_connection_with_codec(service, stream, Arc::new(JsonIpcCodec)).await
}

pub async fn serve_connection_with_codec<S>(
    service: Arc<DaemonService>,
    stream: S,
    codec: Arc<dyn IpcCodec>,
) -> Result<(), MooError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut reader, writer) = tokio::io::split(stream);
    let subscription = service.as_ref() as &dyn SubscriptionControlCapability;
    let mut lease = subscription
        .subscribe(Vec::new())
        .await
        .map_err(|err| moo::MooError::Internal(err.to_string()))?;
    let subscriber_id = lease.subscriber_id;
    let generation = NEXT_GENERATION.fetch_add(1, Ordering::SeqCst);
    let active_after_start = ACTIVE_SESSIONS.fetch_add(1, Ordering::SeqCst) + 1;
    tracing::info!(?subscriber_id, "IPC client connected");
    tracing::info!(
        target: "tui_attach_trace",
        subscriber_id = ?subscriber_id,
        generation,
        active_sessions = active_after_start,
        "TUI_SESSION_START"
    );
    let interests = Arc::new(Mutex::new(HashSet::<SubscriptionKey>::new()));

    // Single outbound channel: requests and events share one writer.
    let (outbound_tx, mut outbound_rx) = mpsc::channel::<IpcMessage>(256);
    let writer = Arc::new(Mutex::new(writer));

    // Subscriber-scoped quote stream: drained and dropped. The IPC event wire
    // stream flows exclusively through SubscribeEvents (broadcast); the
    // per-subscriber BasicQuote stream is not part of the IPC event format.
    let mut scoped_quotes = lease.receiver;
    let scoped_event_task = tokio::spawn(async move {
        while scoped_quotes.recv().await.is_some() {
            // Per-subscriber BasicQuote stream is intentionally not forwarded.
        }
    });

    // Writer task: drains outbound channel, writes framed messages.
    let writer_task = {
        let writer = Arc::clone(&writer);
        let codec = Arc::clone(&codec);
        tokio::spawn(async move {
            while let Some(msg) = outbound_rx.recv().await {
                let bytes = match codec.encode(&msg) {
                    Ok(b) => b,
                    Err(e) => {
                        tracing::warn!(error = %e, "failed to encode outbound message");
                        continue;
                    }
                };
                let mut w = writer.lock().await;
                if let Err(e) = write_framed_message(&mut *w, &bytes).await {
                    tracing::warn!(error = %e, "failed to write outbound message");
                    break;
                }
            }
        })
    };

    if let Some(snapshot) = lease.initial_snapshot.take() {
        let msg = IpcMessage::Response(IpcResponse::MarketDataSnapshot {
            security: snapshot.security.clone(),
            quote: snapshot,
        });
        let _ = outbound_tx.send(msg).await;
    }

    let read_result = read_loop(
        &mut reader,
        &outbound_tx,
        codec.as_ref(),
        subscription,
        &service,
        subscriber_id,
        &interests,
    )
    .await;

    writer_task.abort();
    scoped_event_task.abort();
    let cleanup_result = subscription.remove_subscriber(subscriber_id).await;
    let active_after_end = ACTIVE_SESSIONS
        .fetch_sub(1, Ordering::SeqCst)
        .saturating_sub(1);
    tracing::info!(
        target: "tui_attach_trace",
        subscriber_id = ?subscriber_id,
        generation,
        active_sessions = active_after_end,
        "TUI_SESSION_END"
    );
    tracing::info!(target: "tui_attach_trace", subscriber_id = ?subscriber_id, "DAEMON_TIMELINE_LEASE_RELEASED");
    tracing::info!(
        ?subscriber_id,
        "IPC client disconnected and subscriber cleaned up"
    );
    read_result.and(cleanup_result.map_err(|err| moo::MooError::Internal(err.to_string())))
}

async fn read_loop<R>(
    reader: &mut R,
    outbound: &mpsc::Sender<IpcMessage>,
    codec: &dyn IpcCodec,
    subscription: &dyn SubscriptionControlCapability,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
) -> Result<(), MooError>
where
    R: AsyncRead + Unpin,
{
    let mut event_forwarder = EventForwarder::default();
    loop {
        let bytes = match read_framed_message_checked(reader, DEFAULT_MAX_FRAME_LEN).await {
            Ok(bytes) => bytes,
            Err(IpcFrameReadError::Disconnected(message)) => {
                tracing::debug!(message = %moo::security::redact_sensitive_text(&message, 256), "IPC client disconnected while reading frame");
                return Ok(());
            }
            Err(IpcFrameReadError::Malformed(err)) => return Err(err),
        };
        match codec.decode(&bytes)? {
            IpcMessage::Request(request) => match request {
                IpcRequest::SubscribeEvents { request_id } => {
                    if event_forwarder.is_empty() {
                        start_event_forwarder(
                            &mut event_forwarder,
                            subscription,
                            outbound.clone(),
                            HashSet::new(),
                        )
                        .await;
                    }
                    let msg = IpcMessage::Response(IpcResponse::EventsSubscribed { request_id });
                    let _ = outbound.send(msg).await;
                }
                IpcRequest::SubscribeEventsWithCapabilities {
                    request_id,
                    event_capabilities,
                } => {
                    if event_forwarder.is_empty() {
                        let caps: HashSet<IpcEventCapability> =
                            event_capabilities.iter().copied().collect();
                        let accepted: Vec<IpcEventCapability> = caps.iter().copied().collect();
                        start_event_forwarder(
                            &mut event_forwarder,
                            subscription,
                            outbound.clone(),
                            caps,
                        )
                        .await;
                        let msg =
                            IpcMessage::Response(IpcResponse::EventsSubscribedWithCapabilities {
                                request_id,
                                accepted_capabilities: accepted,
                            });
                        let _ = outbound.send(msg).await;
                    } else {
                        // Already subscribed — ack without re-subscribing.
                        let msg =
                            IpcMessage::Response(IpcResponse::EventsSubscribedWithCapabilities {
                                request_id,
                                accepted_capabilities: event_capabilities,
                            });
                        let _ = outbound.send(msg).await;
                    }
                }
                _ => {
                    handle_request(outbound, codec, service, subscriber_id, interests, request)
                        .await?;
                }
            },
            IpcMessage::Response(_) => {
                let msg = IpcMessage::Response(IpcResponse::ConnectionError {
                    message: "client must send IpcRequest messages".to_string(),
                });
                let _ = outbound.send(msg).await;
            }
            IpcMessage::Event(_) => {
                let msg = IpcMessage::Response(IpcResponse::ConnectionError {
                    message: "client must send IpcRequest messages, not Events".to_string(),
                });
                let _ = outbound.send(msg).await;
            }
        }
    }
}

#[derive(Default)]
struct EventForwarder {
    task: Option<JoinHandle<()>>,
}

impl EventForwarder {
    fn is_empty(&self) -> bool {
        self.task.is_none()
    }

    fn start(&mut self, task: JoinHandle<()>) {
        debug_assert!(self.task.is_none());
        self.task = Some(task);
    }
}

impl Drop for EventForwarder {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Start the per-session event forwarding task.  When `caps` contains
/// `TimelineByKey`, legacy (non-keyed) timeline events are silently
/// dropped before they reach the outbound channel, saving serialization
/// and socket I/O.
async fn start_event_forwarder(
    forwarder: &mut EventForwarder,
    subscription: &dyn moo_subscription_runtime::SubscriptionControlCapability,
    outbound: mpsc::Sender<IpcMessage>,
    caps: HashSet<IpcEventCapability>,
) {
    let mut rx = subscription.subscribe_events().await;
    let suppress_legacy_timeline = caps.contains(&IpcEventCapability::TimelineByKey);
    forwarder.start(tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    if suppress_legacy_timeline && is_legacy_timeline_event(&event) {
                        continue;
                    }
                    log_timeline_event_trace(&event);
                    if outbound.send(IpcMessage::Event(event)).await.is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "IPC event consumer lagged; resuming without creating a replacement consumer");
                }
            }
        }
    }));
}

/// Returns `true` for legacy (non-keyed) timeline events that are
/// superseded by the `*ByKey` variants.
fn is_legacy_timeline_event(event: &moo::IpcEvent) -> bool {
    matches!(
        event,
        moo::IpcEvent::TimelineSnapshotUpdated(_)
            | moo::IpcEvent::TimelineReplacement(_)
            | moo::IpcEvent::TimelineStatus(_)
            | moo::IpcEvent::TimelineResetRequired(_)
    )
}

fn log_timeline_event_trace(event: &moo::IpcEvent) {
    match event {
        moo::IpcEvent::TimelineViewUpdated(view) => {
            tracing::info!(
                symbol = %moo::api::helpers::format_symbol(&view.symbol),
                point_count = view.items.len(),
                "TIMELINE_IPC_TRACE stage=IPC_SEND"
            );
        }
        moo::IpcEvent::TimelineSnapshotUpdated(snapshot)
        | moo::IpcEvent::TimelineReplacement(snapshot) => {
            tracing::info!(
                target: "timeline_evidence",
                symbol = %moo::api::helpers::format_symbol(&snapshot.symbol),
                point_count = snapshot.points.len(),
                status = ?snapshot.status,
                "TIMELINE_IPC_SEND_SNAPSHOT"
            );
        }
        moo::IpcEvent::TimelineStatus(status) => {
            tracing::info!(
                target: "timeline_evidence",
                symbol = %moo::api::helpers::format_symbol(&status.symbol),
                status = ?status.status,
                "TIMELINE_IPC_SEND_STATUS"
            );
        }
        _ => {}
    }
}

/// Process-wide count of currently-active daemon TUI/IPC sessions. Each connect
/// increments, each disconnect decrements; used as a leak-check vector across
/// repeated TUI reconnect cycles (active count must return to baseline after
/// every TUI exit).
static ACTIVE_SESSIONS: AtomicUsize = AtomicUsize::new(0);
static NEXT_GENERATION: AtomicUsize = AtomicUsize::new(1);
