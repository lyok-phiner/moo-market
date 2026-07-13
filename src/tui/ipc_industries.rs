use crate::{
    client::{send_recv, with_ipc_runtime},
    IndustryPlateView, IpcRequest, IpcResponse, Security,
};

use super::ipc::{TuiIpcClient, REQUEST_ID_US_5M_GAINERS};

impl TuiIpcClient {
    pub fn load_industries(
        &self,
        symbols: Vec<Security>,
    ) -> Result<Vec<IndustryPlateView>, String> {
        if symbols.is_empty() {
            return Ok(vec![]);
        }
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|runtime| {
            runtime.block_on(async move {
                match send_recv(
                    &socket_path,
                    &codec,
                    IpcRequest::GetIndustries {
                        request_id: Some(REQUEST_ID_US_5M_GAINERS + 1),
                        symbols,
                    },
                )
                .await?
                {
                    IpcResponse::IndustriesResult { industries, .. } => Ok(industries),
                    IpcResponse::MarketDataViewError { message, .. } => Err(message),
                    other => Err(format!("unexpected GetIndustries response: {other:?}")),
                }
            })
        })
    }
}
