use crate::ipc::{
    handlers_custom_groups::{
        handle_add_symbols_to_custom_group, handle_add_to_watchlist,
        handle_get_custom_group_symbols, handle_list_custom_groups, handle_move_watchlist_item,
        handle_refresh_watchlist, handle_remove_from_watchlist,
        handle_remove_symbols_from_custom_group, handle_set_custom_group_symbols,
    },
    handlers_feed_views::handle_feed_view_request,
    handlers_market_breadth::handle_get_market_breadth,
    handlers_market_data_views::{handle_get_symbol_view, handle_get_watchlist_market_data_view},
    handlers_product_pilot::handle_product_bootstrap_pilot,
    handlers_resident_manifest::handle_resident_manifest_snapshot,
    handlers_response::send_response,
    handlers_status::handle_get_status,
    handlers_subscriptions::handle_subscription_request,
    handlers_timeline::handle_timeline_request,
    handlers_us_industry::handle_get_us_industry_movers,
    handlers_warm_bootstrap::handle_warm_bootstrap_pilot,
    handlers_watchlist::{
        handle_get_configured_watchlist_group, handle_get_configured_watchlist_securities,
        handle_get_watchlist, handle_get_watchlist_groups, handle_get_watchlist_groups_from_opend,
        handle_get_watchlist_securities, handle_get_watchlist_view,
        handle_modify_configured_watchlist, handle_modify_watchlist,
    },
};
use moo::{
    ipc::{IpcCodec, IpcMessage, IpcRequest, IpcResponse},
    MooError,
};

use crate::daemon::{DaemonService, SubscriberId, SubscriptionKey};

use std::{collections::HashSet, sync::Arc};
use tokio::sync::{mpsc, Mutex};

pub async fn handle_request(
    outbound: &mpsc::Sender<IpcMessage>,
    _codec: &dyn IpcCodec,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    request: IpcRequest,
) -> Result<(), MooError> {
    // Count request messages at the daemon boundary. Relaxed atomic-like
    // accounting is intentionally kept inside the existing service lock so
    // default runtime behavior remains unchanged.
    service.record_ipc_request().await;
    match request {
        request @ (IpcRequest::GetOrderBookView { .. }
        | IpcRequest::GetTickerView { .. }
        | IpcRequest::GetCandlesView { .. }
        | IpcRequest::GetMarketDataView { .. }
        | IpcRequest::GetSnapshot { .. }) => {
            handle_feed_view_request(outbound, service, request).await
        }
        request @ (IpcRequest::GetTimelineView { .. }
        | IpcRequest::GetTimelineSnapshot { .. }
        | IpcRequest::ResyncTimeline { .. }
        | IpcRequest::GetTimelineViewByKey { .. }
        | IpcRequest::GetTimelineSnapshotByKey { .. }
        | IpcRequest::ResyncTimelineByKey { .. }
        | IpcRequest::WatchTimelineByKey { .. }
        | IpcRequest::UnwatchTimelineByKey { .. }) => {
            handle_timeline_request(
                outbound,
                service as &dyn moo_market_data_service::TimelineProviderCapability,
                service as &dyn moo_subscription_runtime::SubscriptionControlCapability,
                subscriber_id,
                request,
            )
            .await
        }
        IpcRequest::GetSymbolView { request_id, symbol } => {
            handle_get_symbol_view(
                outbound,
                service as &dyn moo_market_data_service::MarketDataViewsCapability,
                request_id,
                symbol,
            )
            .await
        }
        IpcRequest::GetWatchlistMarketDataView {
            request_id,
            group_name,
            periods,
        } => {
            handle_get_watchlist_market_data_view(
                outbound,
                service as &dyn moo_market_data_service::MarketDataViewsCapability,
                request_id,
                group_name,
                periods,
            )
            .await
        }
        request @ (IpcRequest::WatchTimeline { .. }
        | IpcRequest::UnwatchTimeline { .. }
        | IpcRequest::EnsureSymbolFeeds { .. }
        | IpcRequest::ReleaseSymbolFeeds { .. }
        | IpcRequest::Subscribe { .. }
        | IpcRequest::Unsubscribe { .. }) => {
            handle_subscription_request(
                outbound,
                service as &dyn moo_subscription_runtime::SubscriptionControlCapability,
                subscriber_id,
                interests,
                request,
            )
            .await
        }
        IpcRequest::GetStatus { request_id } => {
            handle_get_status(
                outbound,
                service as &dyn crate::daemon::StatusHealthCapability,
                request_id,
            )
            .await
        }
        IpcRequest::GetWatchlist { request_id } => {
            handle_get_watchlist(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
            )
            .await
        }
        IpcRequest::GetWatchlistView { request_id } => {
            handle_get_watchlist_view(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
            )
            .await
        }

        IpcRequest::RefreshWatchlist { request_id } => {
            handle_refresh_watchlist(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
            )
            .await
        }
        IpcRequest::AddToWatchlist {
            request_id,
            group_name,
            securities,
        } => {
            handle_add_to_watchlist(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                group_name,
                securities,
            )
            .await
        }
        IpcRequest::RemoveFromWatchlist {
            request_id,
            group_name,
            securities,
        } => {
            handle_remove_from_watchlist(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                group_name,
                securities,
            )
            .await
        }
        IpcRequest::ListCustomGroups {
            request_id,
            force_refresh,
        } => {
            handle_list_custom_groups(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                force_refresh,
            )
            .await
        }
        IpcRequest::GetCustomGroupSymbols {
            request_id,
            group_name,
        } => {
            handle_get_custom_group_symbols(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                group_name,
            )
            .await
        }
        IpcRequest::AddSymbolsToCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            handle_add_symbols_to_custom_group(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                group_name,
                securities,
            )
            .await
        }
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            handle_remove_symbols_from_custom_group(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                group_name,
                securities,
            )
            .await
        }
        IpcRequest::SetCustomGroupSymbols {
            request_id,
            group_name,
            securities,
        } => {
            handle_set_custom_group_symbols(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                group_name,
                securities,
            )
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
                service as &dyn crate::daemon::WatchlistCapability,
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
        IpcRequest::GetWatchlistGroups { request_id } => {
            handle_get_watchlist_groups(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
            )
            .await
        }
        IpcRequest::GetWatchlistGroupsFromOpend { request_id, filter } => {
            handle_get_watchlist_groups_from_opend(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                filter,
            )
            .await
        }
        IpcRequest::GetWatchlistSecurities {
            request_id,
            group_name,
        } => {
            handle_get_watchlist_securities(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                group_name,
            )
            .await
        }
        IpcRequest::ModifyWatchlist {
            request_id,
            group_name,
            operation,
            symbols,
        } => {
            handle_modify_watchlist(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
                moo::ModifyWatchlistRequest {
                    group_name,
                    operation,
                    symbols,
                },
            )
            .await
        }
        IpcRequest::GetConfiguredWatchlistGroup { request_id } => {
            handle_get_configured_watchlist_group(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
            )
            .await
        }
        IpcRequest::GetConfiguredWatchlistSecurities { request_id } => {
            handle_get_configured_watchlist_securities(
                outbound,
                service as &dyn crate::daemon::WatchlistCapability,
                request_id,
            )
            .await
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
                service as &dyn crate::daemon::WatchlistCapability,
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
        IpcRequest::GetUsIndustryMovers { request_id } => {
            handle_get_us_industry_movers(
                outbound,
                service as &dyn crate::daemon::IndustryMarketCapability,
                request_id,
            )
            .await
        }

        IpcRequest::GetMarketBreadth { request_id, market } => {
            handle_get_market_breadth(
                outbound,
                service as &dyn crate::daemon::IndustryMarketCapability,
                request_id,
                market,
            )
            .await
        }
        IpcRequest::ProductBootstrapPilot {
            request_id,
            capabilities,
        } => handle_product_bootstrap_pilot(outbound, service, request_id, capabilities).await,
        IpcRequest::WarmBootstrapPilot {
            request_id,
            capabilities,
            known_sequence_fence,
        } => {
            handle_warm_bootstrap_pilot(
                outbound,
                service as &dyn crate::daemon::WarmBootstrapCapability,
                service as &dyn crate::daemon::WatchlistCapability,
                service as &dyn crate::daemon::StatusHealthCapability,
                request_id,
                capabilities,
                known_sequence_fence,
            )
            .await
        }
        IpcRequest::ResidentManifestSnapshot {
            request_id,
            capabilities,
            after_sequence,
        } => {
            handle_resident_manifest_snapshot(
                outbound,
                service as &dyn moo_market_data_service::ResidentManifestCapability,
                request_id,
                capabilities,
                after_sequence,
            )
            .await
        }
    }
}
