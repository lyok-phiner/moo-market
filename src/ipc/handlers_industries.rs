use tokio::sync::mpsc;

use crate::{
    daemon::DaemonService,
    ipc::{IpcMessage, IpcResponse},
    MooError, Security,
};

pub(crate) async fn handle_get_industries(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    symbols: Vec<Security>,
) -> Result<(), MooError> {
    tracing::info!(
        ?request_id,
        symbols = symbols.len(),
        "IPC GetIndustries request"
    );
    match service.industries(symbols).await {
        Ok(industries) => outbound
            .send(IpcMessage::Response(IpcResponse::IndustriesResult {
                request_id,
                industries,
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
        Err(error) => outbound
            .send(IpcMessage::Response(IpcResponse::MarketDataViewError {
                request_id,
                message: error.to_string(),
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into())),
    }
}
