use std::time::SystemTime;

use moo_domain::{Market, Security};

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
    #[serde(default)]
    pub refresh_error: Option<String>,
    #[serde(default)]
    pub cache_hit: bool,
    #[serde(default)]
    pub connection_generation: u64,
}

/// Classify constituent quotes into top gainers (positive, descending, max 30)
/// and top losers (negative, ascending from worst, max 30). The full constituent
/// table preserves the backend order and does not use this sorted view.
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
    gainers.truncate(30);
    losers.truncate(30);
    (gainers, losers)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(symbol: &str, cr: f64) -> IndustryConstituentQuote {
        IndustryConstituentQuote {
            symbol: symbol.to_string(),
            name: String::new(),
            last: 100.0,
            change_rate: cr,
        }
    }

    #[test]
    fn classify_30_positives_returns_30_gainers() {
        let quotes: Vec<_> = (0..35)
            .map(|i| quote(&format!("S{i:02}"), (35 - i) as f64))
            .collect();
        let (gainers, _) = classify_constituents(&quotes);
        assert_eq!(gainers.len(), 30);
        assert!(gainers.iter().all(|q| q.change_rate > 0.0));
        assert!(gainers
            .windows(2)
            .all(|w| w[0].change_rate >= w[1].change_rate));
        assert_eq!(gainers[29].symbol, "S29");
        assert_eq!(gainers[0].symbol, "S00");
    }

    #[test]
    fn classify_30_negatives_returns_30_losers() {
        let quotes: Vec<_> = (0..35)
            .map(|i| quote(&format!("S{i:02}"), -(35 - i) as f64))
            .collect();
        let (gainers, losers) = classify_constituents(&quotes);
        assert_eq!(losers.len(), 30);
        assert!(losers.iter().all(|q| q.change_rate < 0.0));
        assert!(losers
            .windows(2)
            .all(|w| w[0].change_rate <= w[1].change_rate));
        assert_eq!(losers[29].symbol, "S29");
        assert_eq!(losers[0].symbol, "S00");
        assert!(gainers.is_empty());
    }

    #[test]
    fn ipc_round_trip_preserves_30_rows() {
        let gainers: Vec<_> = (0..30)
            .map(|i| quote(&format!("G{i:02}"), (30 - i) as f64))
            .collect();
        let losers: Vec<_> = (0..30)
            .map(|i| quote(&format!("L{i:02}"), -(30 - i) as f64))
            .collect();
        let result = IndustryDetailResult {
            industry_code: "TEST".into(),
            industry_name: "Test".into(),
            change_pct: Some(1.0),
            up_count: 30,
            down_count: 30,
            flat_count: 0,
            valid_count: 60,
            constituent_count: 60,
            top_gainers: gainers.clone(),
            top_losers: losers.clone(),
            constituents: Vec::new(),
            fetched_at: std::time::SystemTime::now(),
            stale: false,
            refresh_error: None,
            cache_hit: false,
            connection_generation: 0,
        };
        let json = serde_json::to_string(&result).unwrap();
        let decoded: IndustryDetailResult = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.top_gainers.len(), 30);
        assert_eq!(decoded.top_losers.len(), 30);
        assert_eq!(decoded.top_gainers[29].symbol, "G29");
        assert_eq!(decoded.top_losers[29].symbol, "L29");
        assert_eq!(decoded.top_gainers[0].symbol, "G00");
        assert_eq!(decoded.top_losers[0].symbol, "L00");
        assert!(!decoded.stale);
        assert_eq!(decoded.refresh_error, None);
        assert!(!decoded.cache_hit);
        assert_eq!(decoded.connection_generation, 0);
    }
}
