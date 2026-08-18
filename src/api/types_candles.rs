use super::types::{DataFreshness, FeedDataStatus, Security};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GetCandlesResult {
    pub security: Security,
    pub period: KlinePeriod,
    pub candles: Vec<CandleView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KlinePeriod {
    Min1,
    Min3,
    Min5,
    Min10,
    Min15,
    Min30,
    Min60,
    Min120,
    Min180,
    Min240,
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

impl KlinePeriod {
    pub fn all() -> Vec<Self> {
        vec![
            Self::Min1,
            Self::Min3,
            Self::Min5,
            Self::Min10,
            Self::Min15,
            Self::Min30,
            Self::Min60,
            Self::Min120,
            Self::Min180,
            Self::Min240,
            Self::Day,
            Self::Week,
            Self::Month,
            Self::Quarter,
            Self::Year,
        ]
    }

    /// Display label for the period selector UI.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Min1 => "1m",
            Self::Min3 => "3m",
            Self::Min5 => "5m",
            Self::Min10 => "10m",
            Self::Min15 => "15m",
            Self::Min30 => "30m",
            Self::Min60 => "60m",
            Self::Min120 => "120m",
            Self::Min180 => "180m",
            Self::Min240 => "240m",
            Self::Day => "Day",
            Self::Week => "Week",
            Self::Month => "Month",
            Self::Quarter => "Quarter",
            Self::Year => "Year",
        }
    }
}

impl std::fmt::Display for KlinePeriod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Min3 => write!(f, "3m"),
            Self::Min5 => write!(f, "5m"),
            Self::Min15 => write!(f, "15m"),
            Self::Min30 => write!(f, "30m"),
            Self::Min60 => write!(f, "60m"),
            Self::Min240 => write!(f, "4h"),
            Self::Day => write!(f, "Day"),
            Self::Week => write!(f, "Week"),
            Self::Month => write!(f, "Month"),
            // Matching periods not in the watch dropdown use their label
            _ => write!(f, "{}", self.label()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CandlesView {
    pub symbol: Security,
    pub period: KlinePeriod,
    pub items: Vec<CandleView>,
    pub freshness: Option<DataFreshness>,
    pub status: FeedDataStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CandleView {
    /// Explicit vendor no-trade/blank minute marker.
    #[serde(default)]
    pub is_blank: bool,
    pub time: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: i64,
    pub turnover: Option<String>,
}
