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

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndustryConstituentQuote {
    pub symbol: String,
    pub name: String,
    pub last: f64,
    pub change_rate: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndustryDetailResult {
    pub industry_code: String,
    pub industry_name: String,
    pub change_pct: Option<f64>,
    pub up_count: usize,
    pub down_count: usize,
    pub flat_count: usize,
    pub valid_count: usize,
    pub constituent_count: usize,
    pub top_gainers: Vec<IndustryConstituentQuote>,
    pub top_losers: Vec<IndustryConstituentQuote>,
    pub constituents: Vec<IndustryConstituentQuote>,
    pub fetched_at: SystemTime,
    pub stale: bool,
}

/// Classify a list of constituent quotes into top gainers (positive, descending, max 5)
/// and top losers (negative, ascending from worst, max 5).
pub fn classify_constituents(
    quotes: &[IndustryConstituentQuote],
) -> (Vec<IndustryConstituentQuote>, Vec<IndustryConstituentQuote>) {
    let mut gainers: Vec<_> = quotes
        .iter()
        .filter(|q| q.change_rate > 0.0)
        .cloned()
        .collect();
    let mut losers: Vec<_> = quotes
        .iter()
        .filter(|q| q.change_rate < 0.0)
        .cloned()
        .collect();
    gainers.sort_by(|a, b| {
        b.change_rate
            .total_cmp(&a.change_rate)
            .then_with(|| a.symbol.cmp(&b.symbol))
    });
    losers.sort_by(|a, b| {
        a.change_rate
            .total_cmp(&b.change_rate)
            .then_with(|| a.symbol.cmp(&b.symbol))
    });
    gainers.truncate(20);
    losers.truncate(20);
    (gainers, losers)
}
