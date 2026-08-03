use crate::tui::ipc::TuiIpcClient;
use moo::{
    client::{send_recv, with_ipc_runtime},
    IpcRequest, IpcResponse, Security,
};

impl TuiIpcClient {
    pub fn move_watchlist_item(
        &self,
        mutation_id: u64,
        base_membership_generation: u64,
        base_connection_generation: u64,
        group_name: &str,
        security: Security,
        direction: moo::WatchlistMoveDirection,
    ) -> Result<moo::WatchlistReorderResult, String> {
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
                        mutation_id,
                        base_membership_generation,
                        base_connection_generation,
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
