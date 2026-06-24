use std::{collections::HashSet, sync::Arc};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{mpsc, Mutex},
};

use crate::{
    daemon::{DaemonEvent, DaemonService, SubscriberId, SubscriptionKey},
    ipc::{
        handlers::handle_request, read_framed_message_checked, writer::write_event,
        writer::write_response, IpcCodec, IpcFrameReadError, IpcMessage, IpcRequest, IpcResponse,
        JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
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
    let writer = Arc::new(Mutex::new(writer));
    let mut lease = service.subscribe(Vec::new()).await?;
    let subscriber_id = lease.subscriber_id;
    tracing::info!(?subscriber_id, "IPC client connected");
    let mut receiver = lease.receiver;
    let interests = Arc::new(Mutex::new(HashSet::<SubscriptionKey>::new()));

    if let Some(snapshot) = lease.initial_snapshot.take() {
        write_response(
            &writer,
            codec.as_ref(),
            IpcResponse::MarketDataSnapshot {
                security: snapshot.security.clone(),
                quote: snapshot,
            },
        )
        .await?;
    }

    let write_task = {
        let writer = Arc::clone(&writer);
        let codec = Arc::clone(&codec);
        tokio::spawn(async move { push_loop(&mut receiver, &writer, codec.as_ref()).await })
    };

    let event_task = Arc::new(tokio::sync::Mutex::new(None::<tokio::task::JoinHandle<()>>));

    let read_result = read_loop(
        &mut reader,
        &writer,
        &codec,
        &service,
        subscriber_id,
        &interests,
        &event_task,
    )
    .await;

    write_task.abort();
    if let Some(handle) = event_task.lock().await.take() {
        handle.abort();
    }
    let cleanup_result = service.remove_subscriber(subscriber_id).await;
    tracing::info!(
        ?subscriber_id,
        "IPC client disconnected and subscriber cleaned up"
    );
    read_result.and(cleanup_result)
}

#[allow(clippy::too_many_arguments)]
async fn read_loop<R, W>(
    reader: &mut R,
    writer: &Arc<Mutex<W>>,
    codec: &Arc<dyn IpcCodec>,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    event_task: &Arc<tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>>,
) -> Result<(), MooError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    loop {
        let bytes = match read_framed_message_checked(reader, DEFAULT_MAX_FRAME_LEN).await {
            Ok(bytes) => bytes,
            Err(IpcFrameReadError::Disconnected(message)) => {
                tracing::debug!(message, "IPC client disconnected while reading frame");
                return Ok(());
            }
            Err(IpcFrameReadError::Malformed(err)) => return Err(err),
        };
        match codec.as_ref().decode(&bytes)? {
            IpcMessage::Request(request) => match request {
                IpcRequest::SubscribeEvents { request_id } => {
                    let mut ev_task = event_task.lock().await;
                    if ev_task.is_some() {
                        // Already subscribed
                        write_response(
                            writer,
                            codec.as_ref(),
                            IpcResponse::EventsSubscribed { request_id },
                        )
                        .await?;
                    } else {
                        let mut rx = service.subscribe_events().await;
                        let event_writer = Arc::clone(writer);
                        let event_codec = Arc::clone(codec);
                        let handle = tokio::spawn(async move {
                            loop {
                                match rx.recv().await {
                                    Ok(event) => {
                                        if write_event(&event_writer, event_codec.as_ref(), event)
                                            .await
                                            .is_err()
                                        {
                                            break;
                                        }
                                    }
                                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                        continue
                                    }
                                }
                            }
                        });
                        *ev_task = Some(handle);
                        write_response(
                            writer,
                            codec.as_ref(),
                            IpcResponse::EventsSubscribed { request_id },
                        )
                        .await?;
                    }
                }
                _ => {
                    handle_request(
                        writer,
                        codec.as_ref(),
                        service,
                        subscriber_id,
                        interests,
                        request,
                    )
                    .await?;
                }
            },
            IpcMessage::Response(_) => {
                write_response(
                    writer,
                    codec.as_ref(),
                    IpcResponse::ConnectionError {
                        message: "client must send IpcRequest messages".to_string(),
                    },
                )
                .await?;
            }
            IpcMessage::Event(_) => {
                // Events are daemon-to-client only; clients should not send them.
                write_response(
                    writer,
                    codec.as_ref(),
                    IpcResponse::ConnectionError {
                        message: "client must send IpcRequest messages, not Events".to_string(),
                    },
                )
                .await?;
            }
        }
    }
}

async fn push_loop<W>(
    receiver: &mut mpsc::Receiver<DaemonEvent>,
    writer: &Arc<Mutex<W>>,
    codec: &dyn IpcCodec,
) -> Result<(), MooError>
where
    W: AsyncWrite + Unpin,
{
    while let Some(event) = receiver.recv().await {
        match event {
            DaemonEvent::BasicQuote(quote) => {
                write_response(
                    writer,
                    codec,
                    IpcResponse::MarketDataUpdate {
                        security: quote.security.clone(),
                        quote,
                    },
                )
                .await?;
            }
        }
    }
    Ok(())
}
