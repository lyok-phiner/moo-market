//! IPC readiness/health probes used by lifecycle commands (S10).

use std::path::Path;

use moo::{
    client::{send_recv, with_ipc_runtime},
    DaemonStatus, IpcRequest, IpcResponse, JsonIpcCodec,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    Connect(String),
    Protocol(String),
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Connect(message) => write!(f, "IPC connect failed: {message}"),
            Self::Protocol(message) => write!(f, "IPC probe failed: {message}"),
        }
    }
}

/// One GetStatus exchange against the daemon socket. `Ok` means the daemon is
/// IPC-ready; the returned status carries epoch/OpenD health for reporting.
pub fn probe_status(socket_path: &Path) -> Result<DaemonStatus, ProbeError> {
    with_ipc_runtime(|rt| {
        rt.block_on(async move {
            let socket = socket_path.display().to_string();
            let response = send_recv(
                &socket,
                &JsonIpcCodec,
                IpcRequest::GetStatus {
                    request_id: Some(0x51_10),
                },
            )
            .await
            .map_err(ProbeError::Connect)?;
            match response {
                IpcResponse::Status { status, .. } => Ok(status),
                other => Err(ProbeError::Protocol(format!(
                    "unexpected response: {other:?}"
                ))),
            }
        })
    })
}

/// A cheap active-owner probe: a successful connect proves a live listener;
/// a refusal proves a stale socket (matches the S1 daemon lifecycle probe).
pub fn socket_has_live_owner(socket_path: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket_path).is_ok()
}
