use crate::{
    client::{send_recv, with_ipc_runtime},
    tui::ipc::TuiIpcClient,
    IpcRequest, IpcResponse, Security,
};

impl TuiIpcClient {
    pub fn move_watchlist_item(
        &self,
        group_name: &str,
        security: Security,
        direction: crate::WatchlistMoveDirection,
    ) -> Result<crate::WatchlistReorderResult, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        let group_name = group_name.to_string();
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                match send_recv(
                    &socket_path,
                    &codec,
                    IpcRequest::MoveWatchlistItem {
                        request_id: Some(3005),
                        group_name,
                        security,
                        direction,
                    },
                )
                .await?
                {
                    IpcResponse::WatchlistReordered { result, .. } => Ok(result),
                    IpcResponse::CustomGroupError { message, .. } => Err(message),
                    other => Err(format!("unexpected MoveWatchlistItem response: {other:?}")),
                }
            })
        })
    }
}
