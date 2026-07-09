use std::{collections::HashSet, sync::Arc};

use tokio::sync::{mpsc, Mutex};

use crate::{
    daemon::{DaemonService, FeedLeaseOwner, SubscriberId, SubscriptionKey},
    ipc::{
        handlers_custom_groups::{
            handle_add_symbols_to_custom_group, handle_add_to_watchlist,
            handle_get_custom_group_symbols, handle_list_custom_groups, handle_refresh_watchlist,
            handle_remove_from_watchlist, handle_remove_symbols_from_custom_group,
            handle_set_custom_group_symbols,
        },
        handlers_watchlist::{
            handle_get_symbol_view, handle_get_watchlist, handle_get_watchlist_groups,
            handle_get_watchlist_market_data_view, handle_get_watchlist_view,
        },
        IpcCodec, IpcMessage, IpcRequest, IpcResponse,
    },
    MooError, SubType,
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
            handle_get_watchlist(outbound, service, request_id).await
        }
        IpcRequest::GetWatchlistView { request_id } => {
            handle_get_watchlist_view(outbound, service, request_id).await
        }
        IpcRequest::GetSymbolView { request_id, symbol } => {
            handle_get_symbol_view(outbound, service, request_id, symbol).await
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
            handle_refresh_watchlist(outbound, service, request_id).await
        }
        IpcRequest::AddToWatchlist {
            request_id,
            group_name,
            securities,
        } => handle_add_to_watchlist(outbound, service, request_id, group_name, securities).await,
        IpcRequest::RemoveFromWatchlist {
            request_id,
            group_name,
            securities,
        } => {
            handle_remove_from_watchlist(outbound, service, request_id, group_name, securities)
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
        } => handle_list_custom_groups(outbound, service, request_id, force_refresh).await,
        IpcRequest::GetCustomGroupSymbols {
            request_id,
            group_name,
        } => handle_get_custom_group_symbols(outbound, service, request_id, group_name).await,
        IpcRequest::AddSymbolsToCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            handle_add_symbols_to_custom_group(
                outbound, service, request_id, group_name, securities,
            )
            .await
        }
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            handle_remove_symbols_from_custom_group(
                outbound, service, request_id, group_name, securities,
            )
            .await
        }
        IpcRequest::SetCustomGroupSymbols {
            request_id,
            group_name,
            securities,
        } => {
            handle_set_custom_group_symbols(outbound, service, request_id, group_name, securities)
                .await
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
            handle_get_watchlist_market_data_view(
                outbound, service, request_id, group_name, periods,
            )
            .await
        }
        IpcRequest::GetWatchlistGroups { request_id } => {
            handle_get_watchlist_groups(outbound, service, request_id).await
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
