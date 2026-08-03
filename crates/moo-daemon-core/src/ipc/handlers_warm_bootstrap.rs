//! Capability-gated S2 warm bootstrap over legacy-authoritative daemon caches.

use std::{collections::HashSet, time::Instant};
use tokio::sync::mpsc;

use crate::ipc::{handlers_response::send_response, product_compat};
use moo::{
    ipc::{IpcMessage, IpcResponse},
    MooError, ProductCapability,
};

use crate::daemon::{StatusHealthCapability, WarmBootstrapCapability, WatchlistCapability};

pub(super) async fn handle_warm_bootstrap_pilot(
    outbound: &mpsc::Sender<IpcMessage>,
    warm_bootstrap: &dyn WarmBootstrapCapability,
    watchlist: &dyn WatchlistCapability,
    status_health: &dyn StatusHealthCapability,
    request_id: Option<u64>,
    capabilities: Vec<ProductCapability>,
    known_sequence_fence: Option<u64>,
) -> Result<(), MooError> {
    let started = Instant::now();
    warm_bootstrap.record_warm_bootstrap_attempt().await;
    let Some(capability) = product_compat::record_negotiation(&capabilities) else {
        warm_bootstrap.record_warm_bootstrap_fallback().await;
        return unavailable(outbound, request_id, "Product capability V1 is required").await;
    };
    let publication = watchlist.watchlist_membership_publication().await;
    let Some(group) = publication.group.clone() else {
        warm_bootstrap.record_warm_bootstrap_fallback().await;
        return unavailable(outbound, request_id, "configured membership is not ready").await;
    };
    if known_sequence_fence == Some(publication.version) {
        tracing::info!(
            ?request_id,
            sequence_fence = publication.version,
            "warm bootstrap not modified"
        );
    }
    let membership = watchlist.watchlist_snapshot().await;
    let status = status_health.status().await;
    let watchlist_view = watchlist.watchlist_view().await;
    let mut symbols = status.diagnostics.core_symbols.clone();
    symbols.extend(publication.ordered_members.iter().cloned());
    let mut seen = HashSet::new();
    symbols.retain(|symbol| seen.insert(symbol.clone()));
    let symbol_views = warm_bootstrap.warm_cached_symbol_views(&symbols).await;
    let mut timeline_views = Vec::new();
    let mut candles_views = Vec::new();
    for symbol in symbols.iter().take(64).cloned() {
        if let Some(view) = warm_bootstrap
            .warm_cached_timeline_view(symbol.clone())
            .await
        {
            timeline_views.push(view);
        }
        if let Some(view) = warm_bootstrap
            .warm_cached_candles_view(symbol, moo::KlinePeriod::Min1, 390)
            .await
        {
            candles_views.push(view);
        }
    }
    let estimated_payload_bytes =
        serde_json::to_vec(&(&symbol_views, &timeline_views, &candles_views))
            .map_or(0, |bytes| bytes.len());
    warm_bootstrap
        .record_warm_bootstrap_success(
            symbol_views.len(),
            estimated_payload_bytes,
            started.elapsed().as_micros() as u64,
        )
        .await;
    let timeline_view_count = timeline_views.len();
    let candles_view_count = candles_views.len();
    let response = IpcResponse::WarmBootstrapPilot {
        request_id,
        capability,
        daemon_epoch: publication.daemon_epoch,
        source_generation: publication.connection_generation,
        session_identity: moo_domain::today_date_string(),
        status,
        watchlist: watchlist_view,
        sequence_fence: publication.version,
        membership_version: publication.version,
        membership,
        symbol_views,
        timeline_views,
        candles_views,
        estimated_payload_bytes,
    };
    tracing::info!(
        ?request_id,
        configured_group = group.as_str(),
        sequence_fence = publication.version,
        symbol_view_count = seen.len(),
        timeline_view_count,
        candles_view_count,
        payload_bytes = estimated_payload_bytes,
        "warm bootstrap pilot served from legacy caches"
    );
    send_response(outbound, IpcMessage::Response(response)).await
}

async fn unavailable(
    outbound: &mpsc::Sender<IpcMessage>,
    request_id: Option<u64>,
    message: &str,
) -> Result<(), MooError> {
    send_response(
        outbound,
        IpcMessage::Response(IpcResponse::WarmBootstrapPilotUnavailable {
            request_id,
            message: message.into(),
        }),
    )
    .await
}
