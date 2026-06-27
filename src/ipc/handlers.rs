use std::{collections::HashSet, sync::Arc};

use tokio::sync::{mpsc, Mutex};

use crate::{
    daemon::{DaemonService, FeedLeaseOwner, SubscriberId, SubscriptionKey},
    ipc::{IpcCodec, IpcMessage, IpcRequest, IpcResponse},
    MooError, SubType, WatchlistModifyOp,
};

pub(crate) async fn handle_request(
    outbound: &mpsc::Sender<IpcMessage>,
    codec: &dyn IpcCodec,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    request: IpcRequest,
) -> Result<(), MooError> {
    let _ = codec; // still passed for API compatibility
    match request {
        IpcRequest::GetStatus { request_id } => {
            tracing::info!(?request_id, "IPC GetStatus request");
            outbound
                .send(IpcMessage::Response(IpcResponse::Status {
                    request_id,
                    status: service.status().await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetWatchlist { request_id } => {
            tracing::info!(?request_id, "IPC GetWatchlist request");
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistSnapshot {
                    request_id,
                    snapshot: service.watchlist_snapshot().await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetWatchlistView { request_id } => {
            tracing::info!(?request_id, "IPC GetWatchlistView request");
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistView {
                    request_id,
                    view: service.watchlist_view().await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetSymbolView { request_id, symbol } => {
            tracing::info!(?request_id, symbol = ?symbol, "IPC GetSymbolView request");
            outbound
                .send(IpcMessage::Response(IpcResponse::SymbolView {
                    request_id,
                    view: service.symbol_view(symbol).await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetOrderBookView { request_id, symbol } => {
            tracing::info!(?request_id, symbol = ?symbol, "IPC GetOrderBookView request");
            outbound
                .send(IpcMessage::Response(IpcResponse::OrderBookView {
                    request_id,
                    view: service.order_book_view(symbol).await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetTickerView {
            request_id,
            symbol,
            limit,
        } => {
            tracing::info!(?request_id, symbol = ?symbol, limit, "IPC GetTickerView request");
            outbound
                .send(IpcMessage::Response(IpcResponse::TickerView {
                    request_id,
                    view: service.ticker_view(symbol, limit).await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetCandlesView {
            request_id,
            symbol,
            period,
            limit,
        } => {
            tracing::info!(
                ?request_id,
                symbol = ?symbol,
                ?period,
                limit,
                "IPC GetCandlesView request"
            );
            outbound
                .send(IpcMessage::Response(IpcResponse::CandlesView {
                    request_id,
                    view: service.candles_view(symbol, period, limit).await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetTimelineView { request_id, symbol } => {
            tracing::info!(?request_id, symbol = ?symbol, "IPC GetTimelineView request");
            outbound
                .send(IpcMessage::Response(IpcResponse::TimelineView {
                    request_id,
                    view: service.timeline_view(symbol).await,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::EnsureSymbolFeeds {
            request_id,
            symbol,
            feeds,
        } => {
            tracing::info!(
                ?request_id,
                symbol = ?symbol,
                feeds = feeds.len(),
                "IPC EnsureSymbolFeeds request"
            );
            match service
                .ensure_symbol_feeds_for(
                    FeedLeaseOwner(subscriber_id),
                    symbol.clone(),
                    feeds.clone(),
                )
                .await
            {
                Ok(view) => outbound
                    .send(IpcMessage::Response(IpcResponse::SymbolFeedsAck {
                        request_id,
                        symbol,
                        feeds,
                        view,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::SymbolViewError {
                        request_id,
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
            }
        }
        IpcRequest::ReleaseSymbolFeeds {
            request_id,
            symbol,
            feeds,
        } => {
            tracing::info!(
                ?request_id,
                symbol = ?symbol,
                feeds = feeds.len(),
                "IPC ReleaseSymbolFeeds request"
            );
            match service
                .release_symbol_feeds_for(
                    FeedLeaseOwner(subscriber_id),
                    symbol.clone(),
                    feeds.clone(),
                )
                .await
            {
                Ok(view) => outbound
                    .send(IpcMessage::Response(IpcResponse::SymbolFeedsAck {
                        request_id,
                        symbol,
                        feeds,
                        view,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::SymbolViewError {
                        request_id,
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
            }
        }
        IpcRequest::RefreshWatchlist { request_id } => {
            tracing::info!(?request_id, "IPC RefreshWatchlist request");
            match service.refresh_watchlist_runtime().await {
                Ok(result) => {
                    let snapshot = service.watchlist_snapshot().await;
                    outbound
                        .send(IpcMessage::Response(IpcResponse::RefreshWatchlistAck {
                            request_id,
                            snapshot,
                            result,
                        }))
                        .await
                        .map_err(|_| MooError::Internal("outbound channel closed".into()))
                }
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::SymbolViewError {
                        request_id,
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
            }
        }
        IpcRequest::AddToWatchlist {
            request_id,
            group_name,
            securities,
        } => {
            handle_watchlist_modify(
                outbound,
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
            handle_watchlist_modify(
                outbound,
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
                Ok(_snapshots) => {
                    record_interests(interests, &securities, &sub_types).await;
                    outbound
                        .send(IpcMessage::Response(IpcResponse::SubscribeAck {
                            request_id,
                            securities,
                            sub_types,
                        }))
                        .await
                        .map_err(|_| MooError::Internal("outbound channel closed".into()))
                }
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::SubscribeError {
                        request_id,
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
            let result =
                unsubscribe_interests(service, subscriber_id, interests, &securities, &sub_types)
                    .await;
            match result {
                Ok(()) => outbound
                    .send(IpcMessage::Response(IpcResponse::UnsubscribeAck {
                        request_id,
                        securities,
                        sub_types,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::UnsubscribeError {
                        request_id,
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
            match service.get_snapshot(securities).await {
                Ok(results) => outbound
                    .send(IpcMessage::Response(IpcResponse::GetSnapshotResult {
                        request_id,
                        results,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::GetSnapshotError {
                        request_id,
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
            }
        }
        IpcRequest::ListCustomGroups {
            request_id,
            force_refresh,
        } => {
            tracing::info!(?request_id, ?force_refresh, "IPC ListCustomGroups request");
            match service.list_configured_custom_groups().await {
                Ok(groups) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroups {
                        request_id,
                        groups,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupError {
                        request_id,
                        group_name: None,
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
                Ok(items) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupSymbols {
                        request_id,
                        group_name,
                        items,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupError {
                        request_id,
                        group_name: Some(group_name),
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
                Ok(result) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupMutation {
                        request_id,
                        result,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupError {
                        request_id,
                        group_name: Some(group_name),
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
                Ok(result) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupMutation {
                        request_id,
                        result,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupError {
                        request_id,
                        group_name: Some(group_name),
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
                Ok(result) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupSet {
                        request_id,
                        result,
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
                Err(err) => outbound
                    .send(IpcMessage::Response(IpcResponse::CustomGroupError {
                        request_id,
                        group_name: Some(group_name),
                        message: err.to_string(),
                    }))
                    .await
                    .map_err(|_| MooError::Internal("outbound channel closed".into())),
            }
        }
        IpcRequest::SubscribeEvents { request_id } => {
            // SubscribeEvents is handled in session.rs read_loop.
            // This arm exists for pattern exhaustiveness.
            outbound
                .send(IpcMessage::Response(IpcResponse::EventsSubscribed {
                    request_id,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetMarketDataView {
            request_id,
            symbols,
            periods,
        } => {
            tracing::info!(
                ?request_id,
                symbols = symbols.len(),
                periods = ?periods,
                "IPC GetMarketDataView request"
            );
            let view = service.get_market_data_view(symbols, periods).await;
            outbound
                .send(IpcMessage::Response(IpcResponse::MarketDataViewResult {
                    request_id,
                    view,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetWatchlistMarketDataView {
            request_id,
            group_name,
            periods,
        } => {
            tracing::info!(
                ?request_id,
                ?group_name,
                periods = ?periods,
                "IPC GetWatchlistMarketDataView request"
            );
            let view = service
                .get_watchlist_market_data_view(group_name, periods)
                .await;
            outbound
                .send(IpcMessage::Response(
                    IpcResponse::WatchlistMarketDataViewResult { request_id, view },
                ))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        IpcRequest::GetWatchlistGroups { request_id } => {
            tracing::info!(?request_id, "IPC GetWatchlistGroups request");
            let view = service.get_watchlist_groups().await;
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistGroupsResult {
                    request_id,
                    view,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
    }
}

async fn handle_watchlist_modify(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<crate::Security>,
    op: WatchlistModifyOp,
) -> Result<(), MooError> {
    match service
        .modify_configured_watchlist(&group_name, op, securities.clone())
        .await
    {
        Ok(snapshot) => outbound
            .send(IpcMessage::Response(IpcResponse::WatchlistModifyAck {
                request_id,
                group_name,
                securities,
                op,
                snapshot,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        Err(err) => outbound
            .send(IpcMessage::Response(IpcResponse::WatchlistError {
                request_id,
                message: err.to_string(),
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
