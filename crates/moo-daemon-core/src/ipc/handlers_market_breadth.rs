use tokio::sync::mpsc;

use crate::daemon::DaemonService;
use moo::{
    ipc::{IpcMessage, IpcResponse},
    Market, MooError,
};

pub(crate) async fn handle_get_market_breadth(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    market: Market,
) -> Result<(), MooError> {
    tracing::info!(?request_id, ?market, "IPC GetMarketBreadth request");

    // Currently only US market is supported
    if market != Market::Us {
        return Err(MooError::UnexpectedResponse(format!(
            "GetMarketBreadth unsupported market: {market:?}"
        )));
    }

    match service.get_rise_fall_distribution().await {
        Ok(snapshot) => outbound
            .send(IpcMessage::Response(IpcResponse::MarketBreadth {
                request_id,
                snapshot,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        Err(err) => outbound
            .send(IpcMessage::Response(IpcResponse::MarketDataViewError {
                request_id,
                message: err.to_string(),
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
    }
}
