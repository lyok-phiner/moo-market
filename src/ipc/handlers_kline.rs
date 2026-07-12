use tokio::sync::mpsc;

use crate::{
    daemon::{DaemonService, SubscriberId},
    ipc::{IpcMessage, IpcResponse},
    KlinePeriod, MooError, Security,
};

pub(crate) async fn handle_ensure_kline_history(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    request_id: Option<u64>,
    securities: Vec<Security>,
    period: KlinePeriod,
    max_count: u32,
) -> Result<(), MooError> {
    tracing::info!(
        ?request_id,
        securities = securities.len(),
        ?period,
        max_count,
        "IPC EnsureKlineHistory request"
    );
    let message = match service
        .ensure_kline_history_for_subscriber(subscriber_id, &securities, period, max_count)
        .await
    {
        Ok(results) => IpcResponse::KlineHistory {
            request_id,
            results,
        },
        Err(status) => IpcResponse::KlineHistoryError {
            request_id,
            message: format!("invalid K-line history request: {status:?}"),
            status,
        },
    };
    outbound
        .send(IpcMessage::Response(message))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}
