use crate::{
    daemon::{DaemonService, FeedLeaseOwner, SubscriberId, SubscriptionKey},
    ipc::{
        handlers_custom_groups::{
            handle_add_symbols_to_custom_group, handle_add_to_watchlist,
            handle_get_custom_group_symbols, handle_list_custom_groups, handle_move_watchlist_item,
            handle_refresh_watchlist, handle_remove_from_watchlist,
            handle_remove_symbols_from_custom_group, handle_set_custom_group_symbols,
        },
        handlers_kline::handle_ensure_relative_strength_k1m,
        handlers_market_breadth::handle_get_market_breadth,
        handlers_period_rank::handle_get_us_five_minute_gainers,
        handlers_status::handle_get_status,
        handlers_us_industry::handle_get_us_industry_movers,
        handlers_watchlist::{
            handle_get_configured_watchlist_group, handle_get_configured_watchlist_securities,
            handle_get_symbol_view, handle_get_watchlist, handle_get_watchlist_groups,
            handle_get_watchlist_groups_from_opend, handle_get_watchlist_market_data_view,
            handle_get_watchlist_securities, handle_get_watchlist_view,
            handle_modify_configured_watchlist, handle_modify_watchlist,
        },
        interest_helpers::{record_interests, unsubscribe_interests},
        IpcCodec, IpcMessage, IpcRequest, IpcResponse,
    },
    MooError,
};
use std::{collections::HashSet, sync::Arc};
use tokio::sync::{mpsc, Mutex};
pub(crate) async fn handle_request(
    outbound: &mpsc::Sender<IpcMessage>,
    _codec: &dyn IpcCodec,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    request: IpcRequest,
) -> Result<(), MooError> {
    match request {
        IpcRequest::GetStatus { request_id } => {
            handle_get_status(outbound, service, request_id).await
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
        IpcRequest::GetOrderBookView { request_id, symbol } => outbound
            .send(IpcMessage::Response(IpcResponse::OrderBookView {
                request_id,
                view: service.order_book_view(symbol).await,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        IpcRequest::GetTickerView {
            request_id,
            symbol,
            limit,
        } => outbound
            .send(IpcMessage::Response(IpcResponse::TickerView {
                request_id,
                view: service.ticker_view(symbol, limit).await,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        IpcRequest::GetCandlesView {
            request_id,
            symbol,
            period,
            limit,
        } => outbound
            .send(IpcMessage::Response(IpcResponse::CandlesView {
                request_id,
                view: service.candles_view(symbol, period, limit).await,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        IpcRequest::EnsureRelativeStrengthK1m {
            request_id,
            securities,
        } => {
            handle_ensure_relative_strength_k1m(
                outbound,
                service,
                subscriber_id,
                request_id,
                securities,
            )
            .await
        }
        IpcRequest::GetTimelineView { request_id, symbol } => outbound
            .send(IpcMessage::Response(IpcResponse::TimelineView {
                request_id,
                view: service.timeline_view(symbol).await,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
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
                    FeedLeaseOwner::session(subscriber_id),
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
                    FeedLeaseOwner::session(subscriber_id),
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
        IpcRequest::MoveWatchlistItem {
            request_id,
            mutation_id,
            base_membership_generation,
            base_connection_generation,
            group_name,
            security,
            direction,
        } => {
            handle_move_watchlist_item(
                outbound,
                service,
                request_id,
                mutation_id,
                base_membership_generation,
                base_connection_generation,
                group_name,
                security,
                direction,
            )
            .await
        }
        IpcRequest::SubscribeEvents { request_id } => outbound
            .send(IpcMessage::Response(IpcResponse::EventsSubscribed {
                request_id,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        IpcRequest::GetMarketDataView {
            request_id,
            symbols,
            periods,
        } => {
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
        IpcRequest::GetWatchlistGroupsFromOpend { request_id, filter } => {
            handle_get_watchlist_groups_from_opend(outbound, service, request_id, filter).await
        }
        IpcRequest::GetWatchlistSecurities {
            request_id,
            group_name,
        } => handle_get_watchlist_securities(outbound, service, request_id, group_name).await,
        IpcRequest::ModifyWatchlist {
            request_id,
            group_name,
            operation,
            symbols,
        } => {
            handle_modify_watchlist(
                outbound,
                service,
                request_id,
                crate::ModifyWatchlistRequest {
                    group_name,
                    operation,
                    symbols,
                },
            )
            .await
        }
        IpcRequest::GetConfiguredWatchlistGroup { request_id } => {
            handle_get_configured_watchlist_group(outbound, service, request_id).await
        }
        IpcRequest::GetConfiguredWatchlistSecurities { request_id } => {
            handle_get_configured_watchlist_securities(outbound, service, request_id).await
        }
        IpcRequest::ModifyConfiguredWatchlist {
            request_id,
            mutation_id,
            base_membership_generation,
            base_connection_generation,
            group_name,
            operation,
            symbols,
        } => {
            handle_modify_configured_watchlist(
                outbound,
                service,
                request_id,
                mutation_id,
                base_membership_generation,
                base_connection_generation,
                group_name,
                operation,
                symbols,
            )
            .await
        }
        IpcRequest::GetUsFiveMinuteGainers { request_id } => {
            handle_get_us_five_minute_gainers(outbound, service, request_id).await
        }
        IpcRequest::GetUsIndustryMovers { request_id } => {
            handle_get_us_industry_movers(outbound, service, request_id).await
        }
        IpcRequest::GetIndustryDetail {
            request_id,
            industry_code,
            force_refresh,
        } => {
            crate::ipc::handlers_us_industry::handle_get_industry_detail(
                outbound,
                service,
                request_id,
                industry_code,
                force_refresh,
            )
            .await
        }
        IpcRequest::GetMarketBreadth { request_id, market } => {
            handle_get_market_breadth(outbound, service, request_id, market).await
        }
    }
}
