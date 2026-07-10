use tokio::sync::mpsc;

use crate::{
    daemon::DaemonService,
    ipc::{IpcMessage, IpcResponse},
    MooError,
};

pub(crate) async fn handle_get_us_five_minute_gainers(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetUsFiveMinuteGainers request");
    match service.us_five_minute_gainers().await {
        Ok(result) => outbound
            .send(IpcMessage::Response(
                IpcResponse::UsFiveMinuteGainersResult { request_id, result },
            ))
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
