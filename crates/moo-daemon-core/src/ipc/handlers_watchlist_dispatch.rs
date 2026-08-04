//! 000S.29 — watchlist-family dispatch (sub-dispatcher, like
//! handlers_subscriptions::handle_subscription_request). Keeps handlers.rs a
//! thin composition seam and bounds the watchlist arms in one cohesive file.

use tokio::sync::mpsc;

use crate::daemon::WatchlistCapability;
use crate::ipc::{
    handlers_custom_groups::{
        handle_add_symbols_to_custom_group, handle_add_to_watchlist,
        handle_get_custom_group_symbols, handle_list_custom_groups, handle_move_watchlist_item,
        handle_refresh_watchlist, handle_remove_from_watchlist,
        handle_remove_symbols_from_custom_group, handle_set_custom_group_symbols,
    },
    handlers_watchlist::{
        handle_get_configured_watchlist_group, handle_get_configured_watchlist_securities,
        handle_get_watchlist, handle_get_watchlist_groups, handle_get_watchlist_groups_from_opend,
        handle_get_watchlist_securities, handle_get_watchlist_view,
        handle_modify_configured_watchlist, handle_modify_watchlist,
    },
};
use moo::{
    ipc::{IpcMessage, IpcRequest},
    MooError,
};

pub(super) async fn handle_watchlist_request(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist: &dyn WatchlistCapability,
    request: IpcRequest,
) -> Result<(), MooError> {
    match request {
        IpcRequest::GetWatchlist { request_id } => {
            handle_get_watchlist(outbound, watchlist, request_id).await
        }
        IpcRequest::GetWatchlistView { request_id } => {
            handle_get_watchlist_view(outbound, watchlist, request_id).await
        }

        IpcRequest::RefreshWatchlist { request_id } => {
            handle_refresh_watchlist(outbound, watchlist, request_id).await
        }
        IpcRequest::AddToWatchlist {
            request_id,
            group_name,
            securities,
        } => handle_add_to_watchlist(outbound, watchlist, request_id, group_name, securities).await,
        IpcRequest::RemoveFromWatchlist {
            request_id,
            group_name,
            securities,
        } => {
            handle_remove_from_watchlist(outbound, watchlist, request_id, group_name, securities)
                .await
        }
        IpcRequest::ListCustomGroups {
            request_id,
            force_refresh,
        } => handle_list_custom_groups(outbound, watchlist, request_id, force_refresh).await,
        IpcRequest::GetCustomGroupSymbols {
            request_id,
            group_name,
        } => handle_get_custom_group_symbols(outbound, watchlist, request_id, group_name).await,
        IpcRequest::AddSymbolsToCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            handle_add_symbols_to_custom_group(
                outbound, watchlist, request_id, group_name, securities,
            )
            .await
        }
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id,
            group_name,
            securities,
        } => {
            handle_remove_symbols_from_custom_group(
                outbound, watchlist, request_id, group_name, securities,
            )
            .await
        }
        IpcRequest::SetCustomGroupSymbols {
            request_id,
            group_name,
            securities,
        } => {
            handle_set_custom_group_symbols(outbound, watchlist, request_id, group_name, securities)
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
                watchlist,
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
        IpcRequest::GetWatchlistGroups { request_id } => {
            handle_get_watchlist_groups(outbound, watchlist, request_id).await
        }
        IpcRequest::GetWatchlistGroupsFromOpend { request_id, filter } => {
            handle_get_watchlist_groups_from_opend(outbound, watchlist, request_id, filter).await
        }
        IpcRequest::GetWatchlistSecurities {
            request_id,
            group_name,
        } => handle_get_watchlist_securities(outbound, watchlist, request_id, group_name).await,
        IpcRequest::ModifyWatchlist {
            request_id,
            group_name,
            operation,
            symbols,
        } => {
            handle_modify_watchlist(
                outbound,
                watchlist,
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
            handle_get_configured_watchlist_group(outbound, watchlist, request_id).await
        }
        IpcRequest::GetConfiguredWatchlistSecurities { request_id } => {
            handle_get_configured_watchlist_securities(outbound, watchlist, request_id).await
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
                watchlist,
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
        request => Err(MooError::Internal(format!(
            "watchlist adapter received unsupported request: {request:?}"
        ))),
    }
}
