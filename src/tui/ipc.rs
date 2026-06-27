use crate::{
    client::{send_recv, with_ipc_runtime},
    DaemonStatus, IpcRequest, IpcResponse, JsonIpcCodec, KlinePeriod, WatchlistMarketDataView,
};

const DEFAULT_IPC_SOCKET_PATH: &str = "/tmp/moo.sock";
const REQUEST_ID_STATUS: u64 = 1001;
const REQUEST_ID_WATCHLIST: u64 = 1002;

#[derive(Debug, Clone)]
pub struct TuiLoadResult {
    pub status: DaemonStatus,
    pub watchlist: WatchlistMarketDataView,
}

#[derive(Debug, Clone)]
pub struct TuiIpcClient {
    socket_path: String,
    codec: JsonIpcCodec,
}

impl Default for TuiIpcClient {
    fn default() -> Self {
        Self::new(default_socket_path())
    }
}

impl TuiIpcClient {
    pub fn new(socket_path: impl Into<String>) -> Self {
        Self {
            socket_path: socket_path.into(),
            codec: JsonIpcCodec,
        }
    }

    pub fn socket_path(&self) -> &str {
        &self.socket_path
    }

    pub fn load_watchlist(&self, group_name: Option<String>) -> Result<TuiLoadResult, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                let status = match send_recv(&socket_path, &codec, build_status_request()).await? {
                    IpcResponse::Status { status, .. } => status,
                    other => return Err(format!("unexpected GetStatus response: {other:?}")),
                };

                let watchlist_request = build_watchlist_request(group_name);
                let watchlist = match send_recv(&socket_path, &codec, watchlist_request).await? {
                    IpcResponse::WatchlistMarketDataViewResult { view, .. } => view,
                    other => {
                        return Err(format!(
                            "unexpected GetWatchlistMarketDataView response: {other:?}"
                        ))
                    }
                };

                Ok(TuiLoadResult { status, watchlist })
            })
        })
    }
}

pub fn default_socket_path() -> String {
    std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| DEFAULT_IPC_SOCKET_PATH.to_string())
}

pub fn default_periods() -> Vec<KlinePeriod> {
    vec![KlinePeriod::Min3, KlinePeriod::Min15, KlinePeriod::Min60]
}

pub fn build_status_request() -> IpcRequest {
    IpcRequest::GetStatus {
        request_id: Some(REQUEST_ID_STATUS),
    }
}

pub fn build_watchlist_request(group_name: Option<String>) -> IpcRequest {
    IpcRequest::GetWatchlistMarketDataView {
        request_id: Some(REQUEST_ID_WATCHLIST),
        group_name,
        periods: default_periods(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_requests_use_read_only_ipc_calls_only() {
        match build_status_request() {
            IpcRequest::GetStatus { .. } => {}
            other => panic!("unexpected status request: {other:?}"),
        }

        match build_watchlist_request(Some("Tech".to_string())) {
            IpcRequest::GetWatchlistMarketDataView {
                group_name,
                periods,
                ..
            } => {
                assert_eq!(group_name.as_deref(), Some("Tech"));
                assert_eq!(periods, default_periods());
            }
            other => panic!("unexpected watchlist request: {other:?}"),
        }
    }

    #[test]
    fn all_group_maps_to_none_in_watchlist_request() {
        match build_watchlist_request(None) {
            IpcRequest::GetWatchlistMarketDataView { group_name, .. } => {
                assert_eq!(group_name, None);
            }
            other => panic!("unexpected watchlist request: {other:?}"),
        }
    }

    #[test]
    fn named_group_maps_to_some_in_watchlist_request() {
        match build_watchlist_request(Some("Growth".to_string())) {
            IpcRequest::GetWatchlistMarketDataView { group_name, .. } => {
                assert_eq!(group_name.as_deref(), Some("Growth"));
            }
            other => panic!("unexpected watchlist request: {other:?}"),
        }
    }

    #[test]
    fn default_socket_path_prefers_env_override() {
        let key = "MOO_IPC_SOCKET_PATH";
        let original = std::env::var(key).ok();
        std::env::set_var(key, "/tmp/moo-test.sock");
        assert_eq!(default_socket_path(), "/tmp/moo-test.sock");
        if let Some(value) = original {
            std::env::set_var(key, value);
        } else {
            std::env::remove_var(key);
        }
    }
}
