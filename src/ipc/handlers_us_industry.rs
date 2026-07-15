use tokio::sync::mpsc;

use crate::{
    daemon::DaemonService,
    ipc::{IpcMessage, IpcResponse},
    MooError,
};

pub(crate) async fn handle_get_us_industry_movers(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    match service.us_industry_movers().await {
        Ok(result) => outbound
            .send(IpcMessage::Response(
                IpcResponse::UsIndustryDirectionalRankings { request_id, result },
            ))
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

pub(crate) async fn handle_get_industry_detail(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    industry_code: String,
    force_refresh: bool,
) -> Result<(), MooError> {
    let trimmed = industry_code.trim().to_string();
    if trimmed.is_empty() {
        return outbound
            .send(IpcMessage::Response(IpcResponse::MarketDataViewError {
                request_id,
                message: "invalid empty industry code".into(),
            }))
            .await
            .map_err(|_| MooError::Internal("outbound channel closed".into()));
    }
    match service.get_industry_detail(&trimmed, force_refresh).await {
        Ok(result) => outbound
            .send(IpcMessage::Response(IpcResponse::IndustryDetailResult {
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
