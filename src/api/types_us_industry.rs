use std::time::SystemTime;

use super::{Market, Security};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlateSetType {
    All,
    Industry,
    Region,
    Concept,
    Other,
    Unknown(i32),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlateInfo {
    pub security: Security,
    pub name: String,
    pub plate_type: PlateSetType,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetPlateSetResult {
    pub market: Market,
    pub plate_type: PlateSetType,
    pub plates: Vec<PlateInfo>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndustryMonitorEntry {
    pub plate: Security,
    pub plate_name: String,
    pub last_price: Option<f64>,
    pub change_rate: f64,
    pub change_value: Option<f64>,
    pub raise_count: Option<u64>,
    pub fall_count: Option<u64>,
    pub equal_count: Option<u64>,
    pub market_update_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UsIndustryDirectionalRankings {
    pub gainers: Vec<IndustryMonitorEntry>,
    pub losers: Vec<IndustryMonitorEntry>,
    pub fetched_at: SystemTime,
    pub source_count: usize,
    pub valid_count: usize,
    pub positive_count: usize,
    pub negative_count: usize,
}
