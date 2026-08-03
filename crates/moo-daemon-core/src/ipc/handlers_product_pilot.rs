//! Capability-gated 000R.7 Product bootstrap wire pilot handler.
//!
//! This handler is additive: it reads the same legacy membership publication
//! exposed by typed endpoints and returns it alongside the Product mirror.
//! It does not alter cache authority, leases, lifecycle, or legacy routing.

use std::time::Instant;

use tokio::sync::mpsc;

use crate::ipc::{handlers_response::send_response, product_compat};
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError, ProductCapability,
};

use crate::daemon::DaemonService;

pub(super) async fn handle_product_bootstrap_pilot(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
    capabilities: Vec<ProductCapability>,
) -> Result<(), MooError> {
    let started = Instant::now();
    let Some(capability) = product_compat::record_negotiation(&capabilities) else {
        return send_response(
            outbound,
            IpcMessage::Response(IpcResponse::ProductBootstrapPilotUnavailable {
                request_id,
                message: "Product capability V1 is required".into(),
            }),
        )
        .await;
    };
    let membership = service.watchlist_snapshot().await;
    let publication = service.watchlist_membership_publication().await;
    let Some(group) = publication.group else {
        return send_response(
            outbound,
            IpcMessage::Response(IpcResponse::ProductBootstrapPilotUnavailable {
                request_id,
                message: "configured CUSTOM membership is not ready".into(),
            }),
        )
        .await;
    };
    let bootstrap = product_compat::build_compatibility_bootstrap(
        publication.version,
        publication.daemon_epoch,
        group.as_str(),
        &membership,
        publication.ordered_members,
    )
    .map_err(|error| MooError::Internal(format!("Product bootstrap pilot failed: {error}")))?;
    tracing::info!(
        ?request_id,
        sequence_fence = bootstrap.manifest.sequence_fence,
        payload_bytes = bootstrap.estimated_payload_bytes,
        latency_us = started.elapsed().as_micros(),
        "Product bootstrap wire pilot built beside typed membership"
    );
    send_response(
        outbound,
        IpcMessage::Response(IpcResponse::ProductBootstrapPilot {
            request_id,
            capability,
            manifest: bootstrap.manifest,
            snapshots: bootstrap.snapshots,
            typed_membership: bootstrap.typed_membership,
            estimated_payload_bytes: bootstrap.estimated_payload_bytes,
        }),
    )
    .await
}
