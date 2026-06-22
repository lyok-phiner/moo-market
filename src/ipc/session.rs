use std::{collections::HashSet, sync::Arc};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{mpsc, Mutex},
};

use crate::{
    daemon::{DaemonEvent, DaemonService, SubscriberId, SubscriptionKey},
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, IpcMessage, IpcRequest, IpcResponse,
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
        let bytes = match read_framed_message(reader, DEFAULT_MAX_FRAME_LEN).await {
            Ok(bytes) => bytes,
            Err(MooError::FrameDecode(message))
                if message.contains("early eof")
                    || message.contains("unexpected end of file")
                    || message.contains("UnexpectedEof") =>
            {
                return Ok(())
            }
            Err(err) => return Err(err),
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
        }
    }
}

async fn handle_request<W>(
    writer: &Arc<Mutex<W>>,
    codec: &dyn IpcCodec,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    request: IpcRequest,
) -> Result<(), MooError>
where
    W: AsyncWrite + Unpin,
{
    match request {
        IpcRequest::GetStatus { request_id } => {
            tracing::info!(?request_id, "IPC GetStatus request");
            write_response(
                writer,
                codec,
                IpcResponse::Status {
                    request_id,
                    status: service.status().await,
                },
            )
            .await?;
        }
        IpcRequest::Subscribe {
            request_id,
            securities,
            sub_types,
        } => {
            tracing::info!(
                ?request_id,
                securities = securities.len(),
                sub_types = sub_types.len(),
                "IPC Subscribe request"
            );
            match service
                .add_interests_for_subscriber(subscriber_id, securities.clone(), sub_types.clone())
                .await
            {
                Ok(snapshots) => {
                    {
                        let mut interests = interests.lock().await;
                        for security in &securities {
                            for sub_type in &sub_types {
                                interests.insert(SubscriptionKey::new(security.clone(), *sub_type));
                            }
                        }
                    }
                    write_response(
                        writer,
                        codec,
                        IpcResponse::SubscribeAck {
                            request_id,
                            securities,
                            sub_types,
                        },
                    )
                    .await?;
                    for snapshot in snapshots {
                        write_response(
                            writer,
                            codec,
                            IpcResponse::MarketDataSnapshot {
                                security: snapshot.security.clone(),
                                quote: snapshot,
                            },
                        )
                        .await?;
                    }
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::SubscribeError {
                            request_id,
                            message: err.to_string(),
                        },
                    )
                    .await?;
                }
            }
        }
        IpcRequest::Unsubscribe {
            request_id,
            securities,
            sub_types,
        } => {
            tracing::info!(
                ?request_id,
                securities = securities.len(),
                sub_types = sub_types.len(),
                "IPC Unsubscribe request"
            );
            let mut error = None;
            for security in &securities {
                for sub_type in &sub_types {
                    if let Err(err) = service
                        .unsubscribe(subscriber_id, security, *sub_type)
                        .await
                    {
                        error = Some(err);
                        break;
                    }
                    interests
                        .lock()
                        .await
                        .remove(&SubscriptionKey::new(security.clone(), *sub_type));
                }
                if error.is_some() {
                    break;
                }
            }
            if let Some(err) = error {
                write_response(
                    writer,
                    codec,
                    IpcResponse::UnsubscribeError {
                        request_id,
                        message: err.to_string(),
                    },
                )
                .await?;
            } else {
                write_response(
                    writer,
                    codec,
                    IpcResponse::UnsubscribeAck {
                        request_id,
                        securities,
                        sub_types,
                    },
                )
                .await?;
            }
        }
        IpcRequest::GetSnapshot {
            request_id,
            securities,
            sub_types,
        } => {
            tracing::info!(
                ?request_id,
                securities = securities.len(),
                sub_types = sub_types.len(),
                "IPC GetSnapshot request"
            );
            if sub_types
                .iter()
                .any(|sub_type| *sub_type != crate::SubType::Basic)
            {
                write_response(
                    writer,
                    codec,
                    IpcResponse::GetSnapshotError {
                        request_id,
                        message: "GetSnapshot currently supports only SubType::Basic".to_string(),
                    },
                )
                .await?;
            } else {
                match service.get_snapshot(securities).await {
                    Ok(results) => {
                        write_response(
                            writer,
                            codec,
                            IpcResponse::GetSnapshotResult {
                                request_id,
                                results,
                            },
                        )
                        .await?;
                    }
                    Err(err) => {
                        write_response(
                            writer,
                            codec,
                            IpcResponse::GetSnapshotError {
                                request_id,
                                message: err.to_string(),
                            },
                        )
                        .await?;
                    }
                }
            }
        }
    }
    Ok(())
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

async fn write_response<W>(
    writer: &Arc<Mutex<W>>,
    codec: &dyn IpcCodec,
    response: IpcResponse,
) -> Result<(), MooError>
where
    W: AsyncWrite + Unpin,
{
    let message = IpcMessage::Response(response);
    let bytes = codec.encode(&message)?;
    let mut writer = writer.lock().await;
    write_framed_message(&mut *writer, &bytes).await
}
