use crate::{
    client::{send_recv, with_ipc_runtime},
    GetSnapshotResult, IpcRequest, IpcResponse, Security,
};

use super::ipc::TuiIpcClient;

const REQUEST_ID_STOCK_DETAIL: u64 = 3004;

impl TuiIpcClient {
    pub fn load_stock_snapshot(&self, security: Security) -> Result<GetSnapshotResult, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                match send_recv(
                    &socket_path,
                    &codec,
                    IpcRequest::GetSnapshot {
                        request_id: Some(REQUEST_ID_STOCK_DETAIL),
                        securities: vec![security.clone()],
                        sub_types: Vec::new(),
                    },
                )
                .await?
                {
                    IpcResponse::GetSnapshotResult { mut results, .. } => results
                        .pop()
                        .filter(|result| result.security == security)
                        .ok_or_else(|| "stock snapshot result missing canonical security".into()),
                    IpcResponse::GetSnapshotError { message, .. } => Err(message),
                    other => Err(format!("unexpected GetSnapshot response: {other:?}")),
                }
            })
        })
    }
}
