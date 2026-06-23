use std::{collections::HashSet, sync::Arc};

use tokio::{io::AsyncWrite, sync::Mutex};

use crate::{
    daemon::{DaemonService, FeedLeaseOwner, SubscriberId, SubscriptionKey},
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
        IpcRequest::GetWatchlistView { request_id } => {
            tracing::info!(?request_id, "IPC GetWatchlistView request");
            write_response(
                writer,
                codec,
                IpcResponse::WatchlistView {
                    request_id,
                    view: service.watchlist_view().await,
                },
            )
            .await
        }
        IpcRequest::GetSymbolView { request_id, symbol } => {
            tracing::info!(?request_id, symbol = ?symbol, "IPC GetSymbolView request");
            write_response(
                writer,
                codec,
                IpcResponse::SymbolView {
                    request_id,
                    view: service.symbol_view(symbol).await,
                },
            )
            .await
        }
        IpcRequest::GetOrderBookView { request_id, symbol } => {
            tracing::info!(?request_id, symbol = ?symbol, "IPC GetOrderBookView request");
            write_response(
                writer,
                codec,
                IpcResponse::OrderBookView {
                    request_id,
                    view: service.order_book_view(symbol).await,
                },
            )
            .await
        }
        IpcRequest::GetTickerView {
            request_id,
            symbol,
            limit,
        } => {
            tracing::info!(?request_id, symbol = ?symbol, limit, "IPC GetTickerView request");
            write_response(
                writer,
                codec,
                IpcResponse::TickerView {
                    request_id,
                    view: service.ticker_view(symbol, limit).await,
                },
            )
            .await
        }
        IpcRequest::GetCandlesView {
            request_id,
            symbol,
            period,
            limit,
        } => {
            tracing::info!(?request_id, symbol = ?symbol, ?period, limit, "IPC GetCandlesView request");
            write_response(
                writer,
                codec,
                IpcResponse::CandlesView {
                    request_id,
                    view: service.candles_view(symbol, period, limit).await,
                },
            )
            .await
        }
        IpcRequest::GetTimelineView { request_id, symbol } => {
            tracing::info!(?request_id, symbol = ?symbol, "IPC GetTimelineView request");
            write_response(
                writer,
                codec,
                IpcResponse::TimelineView {
                    request_id,
                    view: service.timeline_view(symbol).await,
                },
            )
            .await
        }
        IpcRequest::EnsureSymbolFeeds {
            request_id,
            symbol,
            feeds,
        } => {
            tracing::info!(?request_id, symbol = ?symbol, feeds = feeds.len(), "IPC EnsureSymbolFeeds request");
            let owner = FeedLeaseOwner(subscriber_id);
            match service
                .ensure_symbol_feeds_for(owner, symbol.clone(), feeds.clone())
                .await
            {
                Ok(view) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::SymbolFeedsAck {
                            request_id,
                            symbol,
                            feeds,
                            view,
                        },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::SymbolViewError {
                            request_id,
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
        }
        IpcRequest::ReleaseSymbolFeeds {
            request_id,
            symbol,
            feeds,
        } => {
            tracing::info!(?request_id, symbol = ?symbol, feeds = feeds.len(), "IPC ReleaseSymbolFeeds request");
            let owner = FeedLeaseOwner(subscriber_id);
            match service
                .release_symbol_feeds_for(owner, symbol.clone(), feeds.clone())
                .await
            {
                Ok(view) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::SymbolFeedsAck {
                            request_id,
                            symbol,
                            feeds,
                            view,
                        },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::SymbolViewError {
                            request_id,
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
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
        IpcRequest::ListCustomGroups {
            request_id,
            force_refresh,
        } => {
            tracing::info!(?request_id, "IPC ListCustomGroups request");
            let force = force_refresh.unwrap_or(false);
            match service.list_custom_groups_cached(force).await {
                Ok(groups) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroups { request_id, groups },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupError {
                            request_id,
                            group_name: None,
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
        }
        IpcRequest::GetCustomGroupSymbols {
            request_id,
            group_name,
        } => {
            tracing::info!(?request_id, group_name = %group_name, "IPC GetCustomGroupSymbols request");
            match service
                .get_configured_custom_group_symbols(&group_name)
                .await
            {
                Ok(items) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupSymbols {
                            request_id,
                            group_name,
                            items,
                        },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupError {
                            request_id,
                            group_name: Some(group_name),
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
        }
        IpcRequest::AddSymbolsToCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            tracing::info!(
                ?request_id,
                group_name = %group_name,
                securities = securities.len(),
                "IPC AddSymbolsToCustomGroup request"
            );
            match service
                .add_symbols_to_configured_custom_group(&group_name, securities)
                .await
            {
                Ok(result) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupMutation { request_id, result },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupError {
                            request_id,
                            group_name: Some(group_name),
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
        }
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            tracing::info!(
                ?request_id,
                group_name = %group_name,
                securities = securities.len(),
                "IPC RemoveSymbolsFromCustomGroup request"
            );
            match service
                .remove_symbols_from_configured_custom_group(&group_name, securities)
                .await
            {
                Ok(result) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupMutation { request_id, result },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupError {
                            request_id,
                            group_name: Some(group_name),
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
        }
        IpcRequest::SetCustomGroupSymbols {
            request_id,
            group_name,
            securities,
        } => {
            tracing::info!(
                ?request_id,
                group_name = %group_name,
                securities = securities.len(),
                "IPC SetCustomGroupSymbols request"
            );
            match service
                .set_configured_custom_group_symbols(&group_name, securities)
                .await
            {
                Ok(result) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupSet { request_id, result },
                    )
                    .await
                }
                Err(err) => {
                    write_response(
                        writer,
                        codec,
                        IpcResponse::CustomGroupError {
                            request_id,
                            group_name: Some(group_name),
                            message: err.to_string(),
                        },
                    )
                    .await
                }
            }
        }
        IpcRequest::SubscribeEvents { request_id } => {
            // SubscribeEvents is handled in session.rs read_loop.
            // This arm exists for pattern exhaustiveness.
            write_response(writer, codec, IpcResponse::EventsSubscribed { request_id }).await
        }
    }
}

#[allow(clippy::too_many_arguments)]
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
