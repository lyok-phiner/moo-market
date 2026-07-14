use super::types::Security;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GetBasicQuoteResult {
    pub security: Security,
    pub quote: Option<BasicQuote>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketSnapshotQuote {
    pub security: Security,
    pub name: Option<String>,
    pub update_time: Option<String>,
    pub last_price: Option<f64>,
    pub open_price: Option<f64>,
    pub high_price: Option<f64>,
    pub low_price: Option<f64>,
    pub prev_close_price: Option<f64>,
    pub volume: Option<f64>,
    pub turnover: Option<f64>,
    pub plate_valid: bool,
    pub plate_raise_count: Option<u64>,
    pub plate_fall_count: Option<u64>,
    pub plate_equal_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GetMarketSnapshotResult {
    pub security: Security,
    pub quote: Option<MarketSnapshotQuote>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GetSnapshotResult {
    pub security: Security,
    pub quote: Option<BasicQuote>,
    pub source: GetSnapshotSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GetSnapshotSource {
    Cache,
    OpenD,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BasicQuote {
    pub security: Security,
    pub name: Option<String>,
    pub is_suspended: bool,
    pub cur_price: f64,
    pub last_close_price: f64,
    pub open_price: f64,
    pub high_price: f64,
    pub low_price: f64,
    pub volume: i64,
    pub turnover: f64,
    pub turnover_rate: f64,
    pub amplitude: f64,
    pub update_time: Option<String>,
    pub update_timestamp: Option<f64>,
}
