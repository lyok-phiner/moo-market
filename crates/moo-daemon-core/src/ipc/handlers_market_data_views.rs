use tokio::sync::mpsc;

use crate::ipc::handlers_response::send_response;
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError, Security,
};
use moo_market_data_service::MarketDataViewsCapability;

pub(super) async fn handle_get_symbol_view(
    outbound: &mpsc::Sender<IpcMessage>,
    market_data_views: &dyn MarketDataViewsCapability,
    request_id: Option<u64>,
    symbol: Security,
) -> Result<(), MooError> {
    tracing::info!(?request_id, symbol = ?symbol, "IPC GetSymbolView request");
    let view = market_data_views.symbol_view(symbol).await;
    tracing::debug!(
        symbol = %moo::api::helpers::format_symbol(&view.symbol),
        cache_hit = view.quote.is_some(),
        "IPC GetSymbolView cache result"
    );
    send_response(
        outbound,
        IpcMessage::Response(IpcResponse::SymbolView { request_id, view }),
    )
    .await
}

pub(super) async fn handle_get_watchlist_market_data_view(
    outbound: &mpsc::Sender<IpcMessage>,
    market_data_views: &dyn MarketDataViewsCapability,
    request_id: Option<u64>,
    group_name: Option<String>,
    periods: Vec<moo::KlinePeriod>,
) -> Result<(), MooError> {
    tracing::info!(
        ?request_id,
        ?group_name,
        periods = ?periods,
        "IPC GetWatchlistMarketDataView request"
    );
    let view = market_data_views
        .get_watchlist_market_data_view(group_name, periods)
        .await;
    send_response(
        outbound,
        IpcMessage::Response(IpcResponse::WatchlistMarketDataViewResult { request_id, view }),
    )
    .await
}
