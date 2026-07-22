pub mod request;

pub use request::IpcRequest;

use moo_domain::{KlinePeriod, Security};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KlineCandleView {
    pub security: Security,
    pub period: KlinePeriod,
    pub time_key: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: Option<u64>,
    pub turnover: Option<f64>,
    pub is_blank: bool,
    pub update_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KlineHistoryStatus {
    Ready,
    AlreadyReady,
    SubscriptionFailed,
    GetKlFailed,
    MalformedResponse,
    SecurityMismatch,
    IntervalMismatch,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KlineHistoryResult {
    pub security: Security,
    pub period: KlinePeriod,
    pub status: KlineHistoryStatus,
    pub candles: Vec<KlineCandleView>,
    pub message: Option<String>,
}
