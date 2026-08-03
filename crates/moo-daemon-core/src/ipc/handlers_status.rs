use tokio::sync::mpsc;

use crate::daemon::StatusHealthCapability;
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError,
};

pub(super) async fn handle_get_status(
    outbound: &mpsc::Sender<IpcMessage>,
    status_capability: &dyn StatusHealthCapability,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(?request_id, "IPC GetStatus request");
    outbound
        .send(IpcMessage::Response(IpcResponse::Status {
            request_id,
            status: status_capability.status().await,
        }))
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}
