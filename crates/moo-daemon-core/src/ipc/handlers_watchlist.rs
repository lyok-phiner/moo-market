use tokio::sync::mpsc;

use crate::daemon::WatchlistCapability;
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError, Security,
};

pub(super) async fn handle_get_watchlist(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetWatchlist request");
    outbound
        .send(IpcMessage::Response(IpcResponse::WatchlistSnapshot {
            request_id,
            snapshot: watchlist_capability.watchlist_snapshot().await,
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

pub(super) async fn handle_get_watchlist_view(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetWatchlistView request");
    outbound
        .send(IpcMessage::Response(IpcResponse::WatchlistView {
            request_id,
            view: watchlist_capability.watchlist_view().await,
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

pub(super) async fn handle_get_configured_watchlist_group(
    outbound: &mpsc::Sender<IpcMessage>,
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    let group = watchlist_capability.configured_watchlist_group().await;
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
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    let group = watchlist_capability.configured_watchlist_group().await;
    let Some(group) = group else {
        return send_watchlist_error(outbound, request_id, MooError::WatchlistGroupNotConfigured)
            .await;
    };
    match watchlist_capability
        .get_watchlist_securities_from_opend(group)
        .await
    {
        Ok(result) => {
            let current = watchlist_capability
                .watchlist_membership_publication()
                .await;
            let connection_generation = watchlist_capability.opend_connection_generation().await;
            let members = result
                .securities
                .iter()
                .map(|item| item.security.clone())
                .collect();
            let publication = watchlist_capability
                .commit_configured_watchlist_membership(
                    current.version,
                    result.group_name.clone(),
                    members,
                    connection_generation,
                    moo_domain::WatchlistPublicationSource::Refresh,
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
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    mutation_id: u64,
    base_membership_generation: u64,
    base_connection_generation: u64,
    group_name: moo::WatchlistGroupName,
    operation: moo::WatchlistModifyOperation,
    symbols: Vec<Security>,
) -> Result<(), MooError> {
    match watchlist_capability
        .modify_watchlist_foundation(moo::ModifyWatchlistRequest {
            group_name,
            operation,
            symbols,
        })
        .await
    {
        Ok(result) => {
            let confirmed_order: Vec<moo::Security> = watchlist_capability
                .get_watchlist_securities_from_opend(result.group_name.clone())
                .await?
                .securities
                .into_iter()
                .map(|item| item.security)
                .collect();
            let confirmed_connection_generation =
                watchlist_capability.opend_connection_generation().await;
            let current = watchlist_capability
                .watchlist_membership_publication()
                .await;
            if current.version != base_membership_generation {
                return send_watchlist_error(
                    outbound,
                    request_id,
                    MooError::UnexpectedResponse("stale watchlist membership mutation base".into()),
                )
                .await;
            }
            let publication = watchlist_capability
                .commit_configured_watchlist_membership(
                    current.version,
                    result.group_name.clone(),
                    confirmed_order.clone(),
                    confirmed_connection_generation,
                    match result.operation {
                        moo::WatchlistModifyOperation::Add => {
                            moo_domain::WatchlistPublicationSource::Add
                        }
                        _ => moo_domain::WatchlistPublicationSource::Delete,
                    },
                )
                .await?;
            let fence = moo::WatchlistMutationFence {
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
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    filter: moo::WatchlistGroupFilter,
) -> Result<(), MooError> {
    match watchlist_capability
        .fetch_watchlist_groups_from_opend(filter)
        .await
    {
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
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    group_name: moo::WatchlistGroupName,
) -> Result<(), MooError> {
    match watchlist_capability
        .get_exact_custom_watchlist_securities(group_name)
        .await
    {
        Ok(result) => {
            let publication = watchlist_capability
                .watchlist_membership_publication()
                .await;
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
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
    request: moo::ModifyWatchlistRequest,
) -> Result<(), MooError> {
    // Capture the authoritative publication state BEFORE the OpenD write so the
    // returned fence can express `base_*` accurately. The legacy request shape
    // does not carry a client-supplied `mutation_id` or `base_*`; we therefore
    // use the current publication version as the base.
    let base_publication = watchlist_capability
        .watchlist_membership_publication()
        .await;
    let base_membership_generation = base_publication.version;
    let daemon_epoch = base_publication.daemon_epoch;

    match watchlist_capability
        .modify_watchlist_foundation(request)
        .await
    {
        Ok(result) => {
            let confirmed_order = watchlist_capability
                .get_watchlist_securities_from_opend(result.group_name.clone())
                .await?
                .securities
                .into_iter()
                .map(|item| item.security)
                .collect();
            let confirmed_connection_generation =
                watchlist_capability.opend_connection_generation().await;

            // The legacy path does not call `commit_configured_watchlist_membership`,
            // so the in-memory publication is not bumped. `confirmed_membership_generation`
            // therefore equals `base_membership_generation`; this faithfully reports
            // the legacy path's semantics (no publication commit, only a confirmed
            // OpenD-confirmed order) rather than fabricating a counter.
            outbound
                .send(IpcMessage::Response(IpcResponse::WatchlistModified {
                    request_id,
                    group_name: result.group_name,
                    operation: result.operation,
                    symbols: result.symbols,
                    confirmed_order,
                    fence: moo::WatchlistMutationFence {
                        daemon_epoch,
                        mutation_id: request_id.unwrap_or_default(),
                        base_membership_generation,
                        confirmed_membership_generation: base_membership_generation,
                        base_connection_generation: confirmed_connection_generation,
                        confirmed_connection_generation,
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
    watchlist_capability: &dyn WatchlistCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetWatchlistGroups request");
    match watchlist_capability
        .get_remote_custom_watchlist_groups()
        .await
    {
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
