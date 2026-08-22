pub use super::types_candles::*;
pub use super::types_quotes::*;
pub use super::types_watchlist::*;
/// Security type classification (mapped from proto::qot_common::SecurityType).
/// Used for validation — option-type securities are currently unsupported.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Default,
)]
pub enum SecurityType {
    #[default]
    Unknown,
    Bond,
    Bwrt,
    Eqty,
    Trust,
    Warrant,
    Index,
    Plate,
    /// Option / derivative
    Drvt,
    PlateSet,
    Future,
    Forex,
    Crypto,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Security {
    pub market: Market,
    pub code: String,
    pub security_type: SecurityType,
}

fn market_order(m: &Market) -> u8 {
    match m {
        Market::Us => 0,
        Market::Hk => 1,
        Market::Cn => 2,
        Market::Unknown(_) => 3,
    }
}

impl PartialOrd for Security {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Security {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        market_order(&self.market)
            .cmp(&market_order(&other.market))
            .then_with(|| self.code.cmp(&other.code))
    }
}

impl Security {
    /// Construct a Security with the given market and code using default SecurityType.
    pub fn new(market: Market, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
            security_type: SecurityType::default(),
        }
    }

    /// Returns `false` if this security's type is explicitly outside the current
    /// application scope (e.g. option/derivative). `Unknown` is conservatively
    /// treated as supported (may be a stock with incomplete metadata).
    pub fn is_supported_market_data(&self) -> bool {
        // Currently only Drvt (option/derivative) is outside scope.
        // This is a product-scope choice, not a daemon-level ban.
        self.security_type != SecurityType::Drvt
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Market {
    Us,
    Hk,
    Cn,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PeriodRankEntry {
    pub rank: u32,
    pub security: Security,
    pub name: String,
    pub current_price: f64,
    pub change_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PeriodRankResult {
    pub all_count: u32,
    pub entries: Vec<PeriodRankEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarketState {
    pub security: Security,
    pub state: MarketStateKind,
    pub source: MarketStateSource,
    /// Raw OpenD market-state enum value, preserved for diagnostics.
    pub raw_state: Option<i32>,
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
    OrderBook,
    Ticker,
    Kline(KlinePeriod),
    Timeline,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetOrderBookResult {
    pub security: Security,
    pub snapshot: Option<OrderBookSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetTickerResult {
    pub security: Security,
    pub items: Vec<TickerItemView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetTimelineResult {
    pub security: Security,
    pub points: Vec<TimelinePointView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
    pub session: Option<MarketSessionMetadata>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SymbolView {
    pub symbol: Security,
    pub display: SymbolDisplay,
    pub quote: Option<QuoteView>,
    pub feed_status: SymbolFeedStatus,
    pub freshness: Option<DataFreshness>,
    pub warnings: Vec<SymbolViewWarning>,
    /// R3M-003 — valid Rolling 3-Minute percentage published by the daemon.
    /// `None` when no rolling state exists, it is still warming up, or the
    /// producing quote could not update rolling history. Numeric on purpose:
    /// formatting belongs to presentation.
    #[serde(default)]
    pub rolling_3m_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SymbolDisplay {
    pub market: String,
    pub code: String,
    pub name: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QuoteView {
    pub last_price: Option<String>,
    pub open_price: Option<String>,
    pub high_price: Option<String>,
    pub low_price: Option<String>,
    pub prev_close_price: Option<String>,
    pub volume: Option<i64>,
    pub turnover: Option<String>,
    pub change: Option<String>,
    pub change_rate: Option<String>,
    pub update_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SymbolFeedStatus {
    pub basic_quote: FeedDataStatus,
    pub order_book: FeedDataStatus,
    pub ticker: FeedDataStatus,
    pub timeline: FeedDataStatus,
    pub kline: Vec<KlineFeedStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KlineFeedStatus {
    pub period: KlinePeriod,
    pub status: FeedDataStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SymbolViewWarning {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MarketDataFeed {
    BasicQuote,
    OrderBook,
    Ticker,
    Kline { period: KlinePeriod },
    Timeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FeedDataStatus {
    NotRequested,
    Subscribing,
    SubscribedNoData,
    Live,
    Stale,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DataFreshness {
    pub last_update_ms: Option<i64>,
    pub age_ms: Option<i64>,
    pub stale_after_ms: i64,
    pub is_stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrderBookView {
    pub symbol: Security,
    pub bids: Vec<OrderBookLevelView>,
    pub asks: Vec<OrderBookLevelView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
    pub status: FeedDataStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrderBookSnapshot {
    pub symbol: Security,
    pub bids: Vec<OrderBookLevelView>,
    pub asks: Vec<OrderBookLevelView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrderBookLevelView {
    pub price: String,
    pub volume: i64,
    pub order_count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TickerView {
    pub symbol: Security,
    pub items: Vec<TickerItemView>,
    pub freshness: Option<DataFreshness>,
    pub status: FeedDataStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TickerItemView {
    pub time: String,
    pub price: String,
    pub volume: i64,
    pub direction: Option<TickDirection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TickDirection {
    Buy,
    Sell,
    Neutral,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarketSessionMetadata {
    pub market_date: String,
    pub session_open: String,
    pub session_close: String,
    pub session_minutes: u16,
    pub timezone: String,
    pub previous_close: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimelineView {
    pub symbol: Security,
    pub items: Vec<TimelinePointView>,
    pub freshness: Option<DataFreshness>,
    pub status: FeedDataStatus,
    pub session: Option<MarketSessionMetadata>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct TimelinePointView {
    pub time: String,
    pub price: String,
    pub volume: Option<i64>,
    pub avg_price: Option<String>,
    pub previous_close: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistGroupTypeFilter {
    Custom,
    System,
    All,
}

impl WatchlistGroupTypeFilter {
    pub fn to_group_type_i32(&self) -> i32 {
        match self {
            WatchlistGroupTypeFilter::Custom => 1,
            WatchlistGroupTypeFilter::System => 2,
            WatchlistGroupTypeFilter::All => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CustomGroupSymbolOp {
    Add,
    MoveOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CustomGroupMutationStatus {
    Complete,
    NoOp,
    PartialFailure,
    Failed,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CustomGroupMutationResult {
    pub group_name: String,
    pub operation: CustomGroupSymbolOp,
    pub requested_symbols: Vec<Security>,
    pub before_items: Vec<WatchlistItem>,
    pub after_items: Vec<WatchlistItem>,
    pub changed_symbols: Vec<Security>,
    pub unchanged_symbols: Vec<Security>,
    pub missing_symbols: Vec<Security>,
    pub status: CustomGroupMutationStatus,
    pub warnings: Vec<WatchlistWarning>,
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CustomGroupSetResult {
    pub group_name: String,
    pub desired_symbols: Vec<Security>,
    pub before_items: Vec<WatchlistItem>,
    pub after_items: Vec<WatchlistItem>,
    pub to_add: Vec<Security>,
    pub to_remove: Vec<Security>,
    pub added: Vec<Security>,
    pub removed: Vec<Security>,
    pub missing_after_set: Vec<Security>,
    pub unexpected_after_set: Vec<Security>,
    pub status: CustomGroupMutationStatus,
    pub warnings: Vec<WatchlistWarning>,
}
// ── MarketDataView types
/// Scope of a market-data view error.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketDataViewErrorScope {
    Snapshot,
    Candle(KlinePeriod),
}

/// An error for a specific data scope within a market-data view entry.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarketDataViewError {
    pub scope: MarketDataViewErrorScope,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarketDataQuoteDisplay {
    pub last: Option<String>,
    pub change: Option<String>,
    pub change_rate: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketDataQuoteSource {
    BasicQuote,
    MarketSnapshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarketDataFallbackSource {
    PreviousTradingDayHistory,
}

/// One symbol's combined market-data view result.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketDataViewEntry {
    pub security: Security,
    pub snapshot: Option<BasicQuote>,
    pub snapshot_source: Option<GetSnapshotSource>,
    pub quote_display: Option<MarketDataQuoteDisplay>,
    pub quote_source: Option<MarketDataQuoteSource>,
    pub quote_time: Option<String>,
    pub market_snapshot: Option<MarketSnapshotQuote>,
    pub fallback_source: Option<MarketDataFallbackSource>,
    pub fallback_reason: Option<String>,
    pub fallback_time: Option<String>,
    pub candles: Vec<CandlesView>,
    pub errors: Vec<MarketDataViewError>,
}

/// Aggregate market-data view for multiple symbols and periods.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketDataView {
    pub results: Vec<MarketDataViewEntry>,
}
// ── Market Breadth types
/// Distribution range type from Qot_GetRiseFallDistribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Hash)]
pub enum RiseFallDistributionType {
    Unknown,
    RiseLimit,
    PositiveInfinity,
    NormalRange,
    NegativeInfinity,
    FallLimit,
}

/// One range bucket from the official rise-fall distribution response.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RiseFallRange {
    pub range_type: RiseFallDistributionType,
    pub left_border: Option<i32>,
    pub right_border: Option<i32>,
    pub stock_count: u64,
}

/// A snapshot of the US market breadth (rise/fall distribution).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketBreadthSnapshot {
    pub market: Market,
    pub plate: Option<Security>,
    pub ranges: Vec<RiseFallRange>,
    pub total_count: u64,
    pub received_at: std::time::SystemTime,
}

#[cfg(test)]
mod rolling_3m_publication_tests {
    use super::*;

    fn sample_view(rolling_3m_pct: Option<f64>) -> SymbolView {
        SymbolView {
            symbol: Security::new(crate::Market::Us, "SPY"),
            display: SymbolDisplay {
                market: "US".to_string(),
                code: "SPY".to_string(),
                name: None,
                label: "US.SPY".to_string(),
            },
            quote: None,
            feed_status: SymbolFeedStatus {
                basic_quote: crate::FeedDataStatus::Live,
                order_book: crate::FeedDataStatus::NotRequested,
                ticker: crate::FeedDataStatus::NotRequested,
                timeline: crate::FeedDataStatus::NotRequested,
                kline: Vec::new(),
            },
            freshness: None,
            warnings: Vec::new(),
            rolling_3m_pct,
        }
    }

    /// R3M-003 §8 — the value survives the actual IPC serde format (JSON).
    #[test]
    fn rolling_3m_pct_survives_ipc_json_round_trip() {
        let view = sample_view(Some(1.25));
        let json = serde_json::to_string(&view).expect("serialize");
        assert!(json.contains("rolling_3m_pct"));
        let decoded: SymbolView = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded.rolling_3m_pct, Some(1.25));
    }

    /// R3M-003 §9 — older messages without the field deserialize as `None`
    /// via `#[serde(default)]`.
    #[test]
    fn missing_rolling_3m_field_deserializes_as_none() {
        let json = serde_json::json!({
            "symbol": { "market": "Us", "code": "SPY", "security_type": "Unknown" },
            "display": {
                "market": "Us",
                "code": "SPY",
                "name": null,
                "label": "US.SPY"
            },
            "quote": null,
            "feed_status": {
                "basic_quote": "Live",
                "order_book": "NotRequested",
                "ticker": "NotRequested",
                "timeline": "NotRequested",
                "kline": []
            },
            "freshness": null,
            "warnings": []
        });
        let decoded: SymbolView =
            serde_json::from_value(json).expect("older payload must deserialize");
        assert_eq!(decoded.rolling_3m_pct, None);
    }
}
