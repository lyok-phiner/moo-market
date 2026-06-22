use std::{collections::HashSet, sync::Arc};

use tokio::{io::AsyncWrite, sync::Mutex};

use crate::{
    daemon::{DaemonService, SubscriberId, SubscriptionKey},
    ipc::{writer::write_response, IpcCodec, IpcRequest, IpcResponse},
    MooError, SubType, WatchlistModifyOp,
};

pub(crate) async fn handle_request<W>(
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
            .await
        }
        IpcRequest::GetWatchlist { request_id } => {
            tracing::info!(?request_id, "IPC GetWatchlist request");
            write_response(
                writer,
                codec,
                IpcResponse::WatchlistSnapshot {
                    request_id,
                    snapshot: service.watchlist_snapshot().await,
                },
            )
            .await
        }
        IpcRequest::RefreshWatchlist { request_id } => {
            tracing::info!(?request_id, "IPC RefreshWatchlist request");
            match service.refresh_configured_watchlist_and_subscribe().await {
                Ok(snapshot) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::RefreshWatchlistAck {
                            request_id,
                            snapshot,
                        },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::WatchlistError {
                            request_id,
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
        }
        IpcRequest::AddToWatchlist {
            request_id,
            group_name,
            securities,
        } => {
            tracing::info!(?request_id, group_name = %group_name, securities = securities.len(), "IPC AddToWatchlist request");
            handle_watchlist_modify(
                writer,
                codec,
                service,
                request_id,
                group_name,
                securities,
                WatchlistModifyOp::Add,
            )
            .await
        }
        IpcRequest::RemoveFromWatchlist {
            request_id,
            group_name,
            securities,
        } => {
            tracing::info!(?request_id, group_name = %group_name, securities = securities.len(), "IPC RemoveFromWatchlist request");
            handle_watchlist_modify(
                writer,
                codec,
                service,
                request_id,
                group_name,
                securities,
                WatchlistModifyOp::Remove,
            )
            .await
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
                    record_interests(interests, &securities, &sub_types).await;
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
                    Ok(())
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
                    .await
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
            match unsubscribe_interests(service, subscriber_id, interests, &securities, &sub_types)
                .await
            {
                Ok(()) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::UnsubscribeAck {
                            request_id,
                            securities,
                            sub_types,
                        },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::UnsubscribeError {
                            request_id,
                            message: err.to_string(),
                        },
                    )
                    .await
                }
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
            if sub_types.iter().any(|sub_type| *sub_type != SubType::Basic) {
                return write_response(
                    writer,
                    codec,
                    IpcResponse::GetSnapshotError {
                        request_id,
                        message: "GetSnapshot currently supports only SubType::Basic".to_string(),
                    },
                )
                .await;
            }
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
                    .await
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
                    .await
                }
            }
        }
    }
}

async fn handle_watchlist_modify<W>(
    writer: &Arc<Mutex<W>>,
    codec: &dyn IpcCodec,
    service: &DaemonService,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<crate::Security>,
    op: WatchlistModifyOp,
) -> Result<(), MooError>
where
    W: AsyncWrite + Unpin,
{
    match service
        .modify_configured_watchlist(&group_name, op, securities.clone())
        .await
    {
        Ok(snapshot) => {
            write_response(
                writer,
                codec,
                IpcResponse::WatchlistModifyAck {
                    request_id,
                    group_name,
                    securities,
                    op,
                    snapshot,
                },
            )
            .await
        }
        Err(err) => {
            write_response(
                writer,
                codec,
                IpcResponse::WatchlistError {
                    request_id,
                    message: err.to_string(),
                },
            )
            .await
        }
    }
}

async fn record_interests(
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    securities: &[crate::Security],
    sub_types: &[SubType],
) {
    let mut interests = interests.lock().await;
    for security in securities {
        for sub_type in sub_types {
            interests.insert(SubscriptionKey::new(security.clone(), *sub_type));
        }
    }
}

async fn unsubscribe_interests(
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    securities: &[crate::Security],
    sub_types: &[SubType],
) -> Result<(), MooError> {
    for security in securities {
        for sub_type in sub_types {
            service
                .unsubscribe(subscriber_id, security, *sub_type)
                .await?;
            interests
                .lock()
                .await
                .remove(&SubscriptionKey::new(security.clone(), *sub_type));
        }
    }
    Ok(())
}
