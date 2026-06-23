use std::{collections::HashSet, sync::Arc};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{mpsc, Mutex},
};

use crate::{
    daemon::{DaemonEvent, DaemonService, SubscriberId, SubscriptionKey},
    ipc::{
        handlers::handle_request, read_framed_message_checked, writer::write_response, IpcCodec,
        IpcFrameReadError, IpcMessage, IpcResponse, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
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

    let read_result = read_loop(
        &mut reader,
        &writer,
        codec.as_ref(),
        &service,
        subscriber_id,
        &interests,
    )
    .await;

    write_task.abort();
    let cleanup_result = service.remove_subscriber(subscriber_id).await;
    tracing::info!(
        ?subscriber_id,
        "IPC client disconnected and subscriber cleaned up"
    );
    read_result.and(cleanup_result)
}

async fn read_loop<R, W>(
    reader: &mut R,
    writer: &Arc<Mutex<W>>,
    codec: &dyn IpcCodec,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
) -> Result<(), MooError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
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
        match codec.decode(&bytes)? {
            IpcMessage::Request(request) => {
                handle_request(writer, codec, service, subscriber_id, interests, request).await?;
            }
            IpcMessage::Response(_) => {
                write_response(
                    writer,
                    codec,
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
                    codec,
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
