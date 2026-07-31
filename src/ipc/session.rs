use std::{collections::HashSet, sync::Arc};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{mpsc, Mutex},
    task::JoinHandle,
};

use crate::{
    daemon::{DaemonEvent, DaemonService, SubscriberId, SubscriptionKey},
    ipc::{
        handlers::handle_request, read_framed_message_checked, write_framed_message, IpcCodec,
        IpcFrameReadError, IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec,
        DEFAULT_MAX_FRAME_LEN,
    },
    MooError,
};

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
    let mut lease = service.subscribe(Vec::new()).await?;
    let subscriber_id = lease.subscriber_id;
    tracing::info!(?subscriber_id, "IPC client connected");
    let interests = Arc::new(Mutex::new(HashSet::<SubscriptionKey>::new()));

    // Single outbound channel: requests and events share one writer.
    let (outbound_tx, mut outbound_rx) = mpsc::channel::<IpcMessage>(256);
    let writer = Arc::new(Mutex::new(writer));

    // Subscriber-scoped K_1M events use the bounded daemon session queue.
    let mut daemon_events = lease.receiver;
    let event_outbound = outbound_tx.clone();
    let scoped_event_task = tokio::spawn(async move {
        while let Some(event) = daemon_events.recv().await {
            if let DaemonEvent::Ipc(event) = event {
                if event_outbound.try_send(IpcMessage::Event(*event)).is_err() {
                    tracing::warn!(
                        ?subscriber_id,
                        "dropping scoped IPC event due to outbound backpressure"
                    );
                }
            }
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
        &service,
        subscriber_id,
        &interests,
    )
    .await;

    writer_task.abort();
    scoped_event_task.abort();
    let cleanup_result = service.remove_subscriber(subscriber_id).await;
    tracing::info!(
        ?subscriber_id,
        "IPC client disconnected and subscriber cleaned up"
    );
    read_result.and(cleanup_result)
}

async fn read_loop<R>(
    reader: &mut R,
    outbound: &mpsc::Sender<IpcMessage>,
    codec: &dyn IpcCodec,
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
                tracing::debug!(message = %crate::security::redact_sensitive_text(&message, 256), "IPC client disconnected while reading frame");
                return Ok(());
            }
            Err(IpcFrameReadError::Malformed(err)) => return Err(err),
        };
        match codec.decode(&bytes)? {
            IpcMessage::Request(request) => match request {
                IpcRequest::SubscribeEvents { request_id } => {
                    if event_forwarder.is_empty() {
                        let mut rx = service.subscribe_events().await;
                        let outbound = outbound.clone();
                        event_forwarder.start(tokio::spawn(async move {
                            loop {
                                match rx.recv().await {
                                    Ok(event) => {
                                        match &event {
                                            crate::IpcEvent::TimelineViewUpdated(view) => {
                                                tracing::info!(
                                                    symbol = %crate::api::helpers::format_symbol(&view.symbol),
                                                    point_count = view.items.len(),
                                                    "TIMELINE_IPC_TRACE stage=IPC_SEND"
                                                );
                                            }
                                            crate::IpcEvent::TimelineSnapshotUpdated(snapshot)
                                            | crate::IpcEvent::TimelineReplacement(snapshot) => {
                                                tracing::info!(
                                                    target: "timeline_evidence",
                                                    symbol = %crate::api::helpers::format_symbol(&snapshot.symbol),
                                                    point_count = snapshot.points.len(),
                                                    status = ?snapshot.status,
                                                    "TIMELINE_IPC_SEND_SNAPSHOT"
                                                );
                                            }
                                            crate::IpcEvent::TimelineStatus(status) => {
                                                tracing::info!(
                                                    target: "timeline_evidence",
                                                    symbol = %crate::api::helpers::format_symbol(&status.symbol),
                                                    status = ?status.status,
                                                    "TIMELINE_IPC_SEND_STATUS"
                                                );
                                            }
                                            _ => {}
                                        }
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
                    let msg = IpcMessage::Response(IpcResponse::EventsSubscribed { request_id });
                    let _ = outbound.send(msg).await;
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
