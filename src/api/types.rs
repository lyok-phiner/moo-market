#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Security {
    pub market: Market,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Market {
    Us,
    Hk,
    Cn,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarketState {
    pub security: Security,
    pub state: MarketStateKind,
    pub source: MarketStateSource,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketStateKind {
    PreMarket,
    Regular,
    AfterHours,
    Closed,
    Halted,
    Auction,
    Unknown(i32),
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketStateSource {
    OpenD,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SubType {
    Basic,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GetBasicQuoteResult {
    pub security: Security,
    pub quote: Option<BasicQuote>,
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
