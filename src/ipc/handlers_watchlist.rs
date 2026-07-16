use tokio::sync::mpsc;

use crate::{
    daemon::DaemonService,
    ipc::{IpcMessage, IpcResponse},
    KlinePeriod, MooError, Security,
};

pub(super) async fn handle_get_watchlist(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetWatchlist request");
    outbound
        .send(IpcMessage::Response(IpcResponse::WatchlistSnapshot {
            request_id,
            snapshot: service.watchlist_snapshot().await,
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

pub(super) async fn handle_get_watchlist_view(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetWatchlistView request");
    outbound
        .send(IpcMessage::Response(IpcResponse::WatchlistView {
            request_id,
            view: service.watchlist_view().await,
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

pub(super) async fn handle_get_symbol_view(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    symbol: Security,
) -> Result<(), MooError> {
    tracing::info!(?request_id, symbol = ?symbol, "IPC GetSymbolView request");
    let view = service.symbol_view(symbol).await;
    tracing::debug!(
        symbol = %crate::api::helpers::format_symbol(&view.symbol),
        cache_hit = view.quote.is_some(),
        "IPC GetSymbolView cache result"
    );
    outbound
        .send(IpcMessage::Response(IpcResponse::SymbolView {
            request_id,
            view,
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

pub(super) async fn handle_get_watchlist_market_data_view(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
) -> Result<(), MooError> {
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

pub(super) async fn handle_get_configured_watchlist_group(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    let group = service.configured_watchlist_group().await;
    tracing::info!(
        ?request_id,
        configured_group_response = if group.is_some() {
            "configured"
        } else {
            "not_configured"
        },
        configured_group_name = group.as_ref().map(|value| value.as_str()),
        "IPC configured Watchlist group discovery"
    );
    outbound
        .send(IpcMessage::Response(
            IpcResponse::ConfiguredWatchlistGroup {
                request_id,
                group_name: group,
            },
        ))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

pub(super) async fn handle_get_configured_watchlist_securities(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    let group = service.configured_watchlist_group().await;
    let Some(group) = group else {
        return send_watchlist_error(outbound, request_id, MooError::WatchlistGroupNotConfigured)
            .await;
    };
    match service.get_watchlist_securities_from_opend(group).await {
        Ok(result) => {
            let current = service.watchlist_membership_publication().await;
            let connection_generation = service.opend_status().await.generation;
            let members = result
                .securities
                .iter()
                .map(|item| item.security.clone())
                .collect();
            let publication = service
                .commit_configured_watchlist_membership(
                    current.version,
                    result.group_name.clone(),
                    members,
                    connection_generation,
                    crate::daemon::watchlist_version::WatchlistPublicationSource::Refresh,
                )
                .await?;
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistSecurities {
                    request_id,
                    daemon_epoch: publication.daemon_epoch,
                    membership_version: publication.version,
                    connection_generation: publication.connection_generation,
                    group_name: result.group_name,
                    securities: result.securities,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        Err(error) => send_watchlist_error(outbound, request_id, error).await,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_modify_configured_watchlist(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    mutation_id: u64,
    base_membership_generation: u64,
    base_connection_generation: u64,
    group_name: crate::WatchlistGroupName,
    operation: crate::WatchlistModifyOperation,
    symbols: Vec<Security>,
) -> Result<(), MooError> {
    match service
        .modify_watchlist_foundation(crate::ModifyWatchlistRequest {
            group_name,
            operation,
            symbols,
        })
        .await
    {
        Ok(result) => {
            let confirmed_order: Vec<crate::Security> = service
                .get_watchlist_securities_from_opend(result.group_name.clone())
                .await?
                .securities
                .into_iter()
                .map(|item| item.security)
                .collect();
            let confirmed_connection_generation = service.opend_status().await.generation;
            let current = service.watchlist_membership_publication().await;
            if current.version != base_membership_generation {
                return send_watchlist_error(
                    outbound,
                    request_id,
                    MooError::UnexpectedResponse("stale watchlist membership mutation base".into()),
                )
                .await;
            }
            let publication = service
                .commit_configured_watchlist_membership(
                    current.version,
                    result.group_name.clone(),
                    confirmed_order.clone(),
                    confirmed_connection_generation,
                    match result.operation {
                        crate::WatchlistModifyOperation::Add => {
                            crate::daemon::watchlist_version::WatchlistPublicationSource::Add
                        }
                        _ => crate::daemon::watchlist_version::WatchlistPublicationSource::Delete,
                    },
                )
                .await?;
            let fence = crate::WatchlistMutationFence {
                daemon_epoch: publication.daemon_epoch,
                mutation_id,
                base_membership_generation,
                confirmed_membership_generation: publication.version,
                base_connection_generation,
                confirmed_connection_generation,
            };
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistModified {
                    request_id,
                    group_name: result.group_name,
                    operation: result.operation,
                    symbols: result.symbols,
                    confirmed_order,
                    fence,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        Err(error) => send_watchlist_error(outbound, request_id, error).await,
    }
}

pub(super) async fn handle_get_watchlist_groups_from_opend(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    filter: crate::WatchlistGroupFilter,
) -> Result<(), MooError> {
    match service.fetch_watchlist_groups_from_opend(filter).await {
        Ok(result) => outbound
            .send(IpcMessage::Response(IpcResponse::WatchlistGroups {
                request_id,
                groups: result.groups,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        Err(error) => send_watchlist_error(outbound, request_id, error).await,
    }
}

pub(super) async fn handle_get_watchlist_securities(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    group_name: crate::WatchlistGroupName,
) -> Result<(), MooError> {
    match service
        .get_exact_custom_watchlist_securities(group_name)
        .await
    {
        Ok(result) => {
            let publication = service.watchlist_membership_publication().await;
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistSecurities {
                    request_id,
                    daemon_epoch: publication.daemon_epoch,
                    membership_version: publication.version,
                    connection_generation: publication.connection_generation,
                    group_name: result.group_name,
                    securities: result.securities,
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        Err(error) => send_watchlist_error(outbound, request_id, error).await,
    }
}

pub(super) async fn handle_modify_watchlist(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    request: crate::ModifyWatchlistRequest,
) -> Result<(), MooError> {
    match service.modify_watchlist_foundation(request).await {
        Ok(result) => {
            let confirmed_order = service
                .get_watchlist_securities_from_opend(result.group_name.clone())
                .await?
                .securities
                .into_iter()
                .map(|item| item.security)
                .collect();
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistModified {
                    request_id,
                    group_name: result.group_name,
                    operation: result.operation,
                    symbols: result.symbols,
                    confirmed_order,
                    fence: crate::WatchlistMutationFence {
                        daemon_epoch: 1,
                        mutation_id: request_id.unwrap_or_default(),
                        base_membership_generation: 0,
                        confirmed_membership_generation: 1,
                        base_connection_generation: 0,
                        confirmed_connection_generation: service.opend_status().await.generation,
                    },
                }))
                .await
                .map_err(|_| MooError::Internal("outbound channel closed".into()))
        }
        Err(error) => send_watchlist_error(outbound, request_id, error).await,
    }
}

async fn send_watchlist_error(
    outbound: &mpsc::Sender<IpcMessage>,
    request_id: Option<u64>,
    error: MooError,
) -> Result<(), MooError> {
    outbound
        .send(IpcMessage::Response(IpcResponse::WatchlistError {
            request_id,
            message: error.to_string(),
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

pub(super) async fn handle_get_watchlist_groups(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetWatchlistGroups request");
    match service.get_remote_custom_watchlist_groups().await {
        Ok(view) => outbound
            .send(IpcMessage::Response(IpcResponse::WatchlistGroupsResult {
                request_id,
                view,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        Err(error) => send_watchlist_error(outbound, request_id, error).await,
    }
}
