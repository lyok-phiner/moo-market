use tokio::sync::mpsc;

use crate::daemon::WatchlistCapability;
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError, Security, WatchlistModifyOp,
};

pub(super) async fn handle_refresh_watchlist(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC RefreshWatchlist request");
    match watchlist_capability.refresh_watchlist_runtime().await {
        Ok(result) => {
            let snapshot = watchlist_capability.watchlist_snapshot().await;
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

pub(super) async fn handle_add_to_watchlist(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    handle_watchlist_modify(
        outbound,
        watchlist_capability,
        request_id,
        group_name,
        securities,
        WatchlistModifyOp::Add,
    )
    .await
}

pub(super) async fn handle_remove_from_watchlist(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    handle_watchlist_modify(
        outbound,
        watchlist_capability,
        request_id,
        group_name,
        securities,
        WatchlistModifyOp::Remove,
    )
    .await
}

pub(super) async fn handle_list_custom_groups(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    force_refresh: Option<bool>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, ?force_refresh, "IPC ListCustomGroups request");
    match watchlist_capability.list_configured_custom_groups().await {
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

pub(super) async fn handle_get_custom_group_symbols(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: String,
) -> Result<(), MooError> {
    tracing::info!(?request_id, group_name = %group_name, "IPC GetCustomGroupSymbols request");
    match watchlist_capability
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

pub(super) async fn handle_add_symbols_to_custom_group(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    tracing::info!(
        ?request_id,
        group_name = %group_name,
        securities = securities.len(),
        "IPC AddSymbolsToCustomGroup request"
    );
    match watchlist_capability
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

pub(super) async fn handle_remove_symbols_from_custom_group(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    tracing::info!(
        ?request_id,
        group_name = %group_name,
        securities = securities.len(),
        "IPC RemoveSymbolsFromCustomGroup request"
    );
    match watchlist_capability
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

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_move_watchlist_item(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    _mutation_id: u64,
    _base_membership_generation: u64,
    _base_connection_generation: u64,
    group_name: String,
    security: Security,
    direction: moo::WatchlistMoveDirection,
) -> Result<(), MooError> {
    match watchlist_capability
        .reorder_configured_custom_group(&group_name, security, direction)
        .await
    {
        Ok(result) => outbound
            .send(IpcMessage::Response(IpcResponse::WatchlistReordered {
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

pub(super) async fn handle_set_custom_group_symbols(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    tracing::info!(
        ?request_id,
        group_name = %group_name,
        securities = securities.len(),
        "IPC SetCustomGroupSymbols request"
    );
    match watchlist_capability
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

async fn handle_watchlist_modify(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: String,
    securities: Vec<Security>,
    op: WatchlistModifyOp,
) -> Result<(), MooError> {
    match watchlist_capability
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
