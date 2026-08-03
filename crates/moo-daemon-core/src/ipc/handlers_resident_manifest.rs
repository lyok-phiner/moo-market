//! S7 capability-gated resident manifest snapshot/replay handler.

use tokio::sync::mpsc;

use crate::ipc::{handlers_response::send_response, product_compat};
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError, ProductCapability,
};

use moo_market_data_service::ResidentManifestCapability;

pub(super) async fn handle_resident_manifest_snapshot(
    outbound: &mpsc::Sender<IpcMessage>,
    manifest_capability: &dyn ResidentManifestCapability,
    request_id: Option<u64>,
    capabilities: Vec<ProductCapability>,
    after_sequence: Option<u64>,
) -> Result<(), MooError> {
    let Some(capability) = product_compat::record_negotiation(&capabilities) else {
        return unavailable(outbound, request_id, "Product capability V1 is required").await;
    };
    let (manifest, sequence_fence, replay) = manifest_capability
        .resident_manifest_snapshot(after_sequence)
        .await;
    if matches!(replay, moo_domain::ResidentReplay::ResyncRequired { .. }) {
        product_compat::record_resync();
    }
    let estimated_payload_bytes = serde_json::to_vec(&(&manifest, &replay)).map_or(0, |v| v.len());
    send_response(
        outbound,
        IpcMessage::Response(IpcResponse::ResidentManifestSnapshot {
            request_id,
            capability,
            manifest,
            sequence_fence,
            replay,
            estimated_payload_bytes,
        }),
    )
    .await
}

async fn unavailable(
    outbound: &mpsc::Sender<IpcMessage>,
    request_id: Option<u64>,
    message: &str,
) -> Result<(), MooError> {
    send_response(
        outbound,
        IpcMessage::Response(IpcResponse::ResidentManifestSnapshotUnavailable {
            request_id,
            message: message.into(),
        }),
    )
    .await
}
