use crate::{
    client::{send_recv, with_ipc_runtime},
    tui::ipc::TuiIpcClient,
    IndustryDetailResult, IpcRequest, IpcResponse, UsIndustryDirectionalRankings,
};

const REQUEST_ID_US_INDUSTRY_TOP20: u64 = 3004;

impl TuiIpcClient {
    pub fn load_us_industry_movers(&self) -> Result<UsIndustryDirectionalRankings, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                match send_recv(&socket_path, &codec, build_us_industry_movers_request()).await? {
                    IpcResponse::UsIndustryDirectionalRankings { result, .. } => Ok(result),
                    IpcResponse::MarketDataViewError { message, .. } => Err(message),
                    other => Err(format!(
                        "unexpected GetUsIndustryMovers response: {other:?}"
                    )),
                }
            })
        })
    }
}

pub fn build_us_industry_movers_request() -> IpcRequest {
    IpcRequest::GetUsIndustryMovers {
        request_id: Some(REQUEST_ID_US_INDUSTRY_TOP20),
    }
}

pub fn load_industry_detail(
    socket_path: &str,
    industry_code: String,
    force_refresh: bool,
) -> Result<IndustryDetailResult, String> {
    let codec = crate::JsonIpcCodec;
    with_ipc_runtime(|rt| {
        rt.block_on(async move {
            match send_recv(
                socket_path,
                &codec,
                IpcRequest::GetIndustryDetail {
                    request_id: Some(3005),
                    industry_code,
                    force_refresh,
                },
            )
            .await?
            {
                IpcResponse::IndustryDetailResult { result, .. } => Ok(result),
                IpcResponse::MarketDataViewError { message, .. } => Err(message),
                other => Err(format!("unexpected GetIndustryDetail response: {other:?}")),
            }
        })
    })
}
