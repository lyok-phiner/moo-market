use crate::{IpcRequest, Security};

const REQUEST_ID_WATCH_TIMELINE_BASE: u64 = 5000;

pub(crate) fn build_watch_timeline_request(security: Security, index: usize) -> IpcRequest {
    IpcRequest::WatchTimeline {
        request_id: Some(REQUEST_ID_WATCH_TIMELINE_BASE + index as u64),
        symbol: security,
    }
}
