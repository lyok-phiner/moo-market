use tokio::sync::mpsc;

use crate::{
    daemon::DaemonService,
    ipc::{IpcMessage, IpcResponse},
    MooError,
};

pub(crate) async fn handle_get_us_industry_top20(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    match service.us_industry_top20().await {
        Ok(result) => outbound
            .send(IpcMessage::Response(IpcResponse::UsIndustryTop20Result {
                request_id,
                result,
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
