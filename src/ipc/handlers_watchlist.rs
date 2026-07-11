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

pub(super) async fn handle_get_watchlist_groups(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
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
