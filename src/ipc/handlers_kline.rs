use tokio::sync::mpsc;

use crate::{
    daemon::{DaemonService, SubscriberId},
    ipc::{IpcMessage, IpcResponse},
    MooError, Security,
};

pub(crate) async fn handle_ensure_relative_strength_k1m(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    request_id: Option<u64>,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    tracing::info!(
        ?request_id,
        securities = securities.len(),
        "IPC EnsureRelativeStrengthK1m request"
    );
    let results = service
        .ensure_relative_strength_k1m_for_subscriber(subscriber_id, &securities)
        .await;
    outbound
        .send(IpcMessage::Response(IpcResponse::KlineHistory {
            request_id,
            results,
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}
