use tokio::sync::mpsc;

use crate::daemon::IndustryMarketCapability;
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError,
};

pub(crate) async fn handle_get_us_industry_movers(
    outbound: &mpsc::Sender<IpcMessage>,
    industry_market: &dyn IndustryMarketCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    match industry_market.us_industry_movers().await {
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
