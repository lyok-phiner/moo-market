use crate::{
    daemon::{DaemonService, SubscriberId, SubscriptionKey},
    ipc::{
        handlers_custom_groups::{
            handle_add_symbols_to_custom_group, handle_add_to_watchlist,
            handle_get_custom_group_symbols, handle_list_custom_groups, handle_move_watchlist_item,
            handle_refresh_watchlist, handle_remove_from_watchlist,
            handle_remove_symbols_from_custom_group, handle_set_custom_group_symbols,
        },
        handlers_feed_views::handle_feed_view_request,
        handlers_kline::handle_ensure_relative_strength_k1m,
        handlers_market_breadth::handle_get_market_breadth,
        handlers_period_rank::handle_get_us_five_minute_gainers,
        handlers_response::send_response,
        handlers_status::handle_get_status,
        handlers_subscriptions::handle_subscription_request,
        handlers_us_industry::handle_get_us_industry_movers,
        handlers_watchlist::{
            handle_get_configured_watchlist_group, handle_get_configured_watchlist_securities,
            handle_get_symbol_view, handle_get_watchlist, handle_get_watchlist_groups,
            handle_get_watchlist_groups_from_opend, handle_get_watchlist_market_data_view,
            handle_get_watchlist_securities, handle_get_watchlist_view,
            handle_modify_configured_watchlist, handle_modify_watchlist,
        },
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
        request @ (IpcRequest::GetOrderBookView { .. }
        | IpcRequest::GetTickerView { .. }
        | IpcRequest::GetCandlesView { .. }
        | IpcRequest::GetTimelineView { .. }
        | IpcRequest::GetMarketDataView { .. }) => {
            handle_feed_view_request(outbound, service, request).await
        }
        request @ (IpcRequest::EnsureSymbolFeeds { .. }
        | IpcRequest::ReleaseSymbolFeeds { .. }
        | IpcRequest::Subscribe { .. }
        | IpcRequest::Unsubscribe { .. }
        | IpcRequest::GetSnapshot { .. }) => {
            handle_subscription_request(outbound, service, subscriber_id, interests, request).await
        }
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
        IpcRequest::SubscribeEvents { request_id } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::EventsSubscribed { request_id }),
            )
            .await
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
