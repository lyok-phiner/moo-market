use crate::{
    client::{send_recv, with_ipc_runtime},
    tui::ipc::TuiIpcClient,
    IpcRequest, IpcResponse, UsIndustryTop20Result,
};

const REQUEST_ID_US_INDUSTRY_TOP20: u64 = 3004;

impl TuiIpcClient {
    pub fn load_us_industry_top20(&self) -> Result<UsIndustryTop20Result, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                match send_recv(&socket_path, &codec, build_us_industry_top20_request()).await? {
                    IpcResponse::UsIndustryTop20Result { result, .. } => Ok(result),
                    IpcResponse::MarketDataViewError { message, .. } => Err(message),
                    other => Err(format!("unexpected GetUsIndustryTop20 response: {other:?}")),
                }
            })
        })
    }
}

pub fn build_us_industry_top20_request() -> IpcRequest {
    IpcRequest::GetUsIndustryTop20 {
        request_id: Some(REQUEST_ID_US_INDUSTRY_TOP20),
    }
}
