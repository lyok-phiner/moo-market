use super::ipc::TuiIpcClient;
use moo::{
    client::{send_recv, with_ipc_runtime},
    IpcRequest, IpcResponse, JsonIpcCodec,
};

#[derive(Debug, Clone)]
pub struct WarmBootstrapResult {
    pub daemon_epoch: u64,
    pub source_generation: u64,
    pub session_identity: String,
    pub status: moo::DaemonStatus,
    pub watchlist: moo::WatchlistView,
    pub sequence_fence: u64,
    pub membership_version: u64,
    pub membership: moo::WatchlistSnapshot,
    pub symbol_views: Vec<moo::SymbolView>,
    pub timeline_views: Vec<moo::TimelineView>,
    pub candles_views: Vec<moo::CandlesView>,
    pub estimated_payload_bytes: usize,
}

impl TuiIpcClient {
    pub fn warm_bootstrap(
        &self,
        known_sequence_fence: Option<u64>,
    ) -> Result<WarmBootstrapResult, String> {
        let socket_path = self.socket_path().to_string();
        let codec = JsonIpcCodec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                match send_recv(
                    &socket_path,
                    &codec,
                    IpcRequest::WarmBootstrapPilot {
                        request_id: Some(9100),
                        capabilities: vec![moo::ProductCapability::V1],
                        known_sequence_fence,
                    },
                )
                .await?
                {
                    IpcResponse::WarmBootstrapPilot {
                        daemon_epoch,
                        source_generation,
                        session_identity,
                        status,
                        watchlist,
                        sequence_fence,
                        membership_version,
                        membership,
                        symbol_views,
                        timeline_views,
                        candles_views,
                        estimated_payload_bytes,
                        ..
                    } => Ok(WarmBootstrapResult {
                        daemon_epoch,
                        source_generation,
                        session_identity,
                        status,
                        watchlist,
                        sequence_fence,
                        membership_version,
                        membership,
                        symbol_views,
                        timeline_views,
                        candles_views,
                        estimated_payload_bytes,
                    }),
                    IpcResponse::WarmBootstrapPilotUnavailable { message, .. } => Err(message),
                    other => Err(format!("unexpected WarmBootstrapPilot response: {other:?}")),
                }
            })
        })
    }
}
