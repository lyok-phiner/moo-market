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
    // Emit bounded daemon receipt diagnostics only when the opt-in sink is configured.
    if let Ok(path) = std::env::var("MOO_BENCHMARK_DIAGNOSTIC_PATH") {
        for sec in &securities {
            let line = serde_json::json!({
                "event": "DaemonRequestReceived",
                "ipc": "EnsureRelativeStrengthK1m",
                "security": crate::api::helpers::format_symbol(sec),
                "request_id": request_id,
            })
            .to_string();
            let _ =
                crate::security::append_private_bounded(path.as_str(), &line, 1024 * 1024, 2048);
        }
    }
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
