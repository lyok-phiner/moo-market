use crate::{
    api::{BasicQuote, GetSnapshotResult, Security, SubType},
    daemon::DaemonStatus,
};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IpcRequest {
    Subscribe {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    Unsubscribe {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    GetSnapshot {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    GetStatus {
        request_id: Option<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IpcResponse {
    SubscribeAck {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    SubscribeError {
        request_id: Option<u64>,
        message: String,
    },
    UnsubscribeAck {
        request_id: Option<u64>,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    },
    UnsubscribeError {
        request_id: Option<u64>,
        message: String,
    },
    GetSnapshotResult {
        request_id: Option<u64>,
        results: Vec<GetSnapshotResult>,
    },
    GetSnapshotError {
        request_id: Option<u64>,
        message: String,
    },
    MarketDataSnapshot {
        security: Security,
        quote: BasicQuote,
    },
    MarketDataUpdate {
        security: Security,
        quote: BasicQuote,
    },
    Status {
        request_id: Option<u64>,
        status: DaemonStatus,
    },
    ConnectionError {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IpcMessage {
    Request(IpcRequest),
    Response(IpcResponse),
}
