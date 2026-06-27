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
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GetMarketSnapshotResult {
    pub security: Security,
    pub quote: Option<MarketSnapshotQuote>,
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

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GetCandlesResult {
    pub security: Security,
    pub period: KlinePeriod,
    pub candles: Vec<CandleView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetTimelineResult {
    pub security: Security,
    pub points: Vec<TimelinePointView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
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

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistSnapshot {
    pub source: WatchlistSource,
    pub load_status: WatchlistLoadStatus,
    pub groups: Vec<WatchlistGroup>,
    pub items: Vec<WatchlistItem>,
    pub ignored_for_subscription: Vec<IgnoredWatchlistItem>,
    pub subscribed_from_watchlist: Vec<Security>,
    pub warnings: Vec<WatchlistWarning>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistLoadStatus {
    Complete,
    Partial,
    Empty,
    Failed,
}

impl Default for WatchlistSnapshot {
    fn default() -> Self {
        Self::empty()
    }
}

impl WatchlistSnapshot {
    pub fn empty() -> Self {
        Self {
            source: WatchlistSource::Empty,
            load_status: WatchlistLoadStatus::Empty,
            groups: Vec::new(),
            items: Vec::new(),
            ignored_for_subscription: Vec::new(),
            subscribed_from_watchlist: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self {
            source: WatchlistSource::Unavailable,
            load_status: WatchlistLoadStatus::Failed,
            groups: Vec::new(),
            items: Vec::new(),
            ignored_for_subscription: Vec::new(),
            subscribed_from_watchlist: Vec::new(),
            warnings: vec![WatchlistWarning {
                code: "watchlist_unavailable".to_string(),
                message: message.into(),
            }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistSource {
    CustomGroupsOnly,
    SelectedCustomGroups,
    AllGroupOnly,
    SelectedGroups,
    AllGroups,
    None,
    Empty,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistGroup {
    pub name: String,
    pub group_type: WatchlistGroupType,
    pub raw_name_hex: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistGroupType {
    System,
    Custom,
    All,
    Unknown(i32),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistItem {
    pub security: Security,
    pub name: Option<String>,
    pub groups: Vec<String>,
    pub security_type: WatchlistSecurityType,
    pub is_us_market: bool,
    pub eligible_for_auto_subscribe: bool,
}

impl WatchlistItem {
    /// Returns true if this watchlist item should be auto-subscribed
    /// during daemon bootstrap. Currently includes US equity, trust/ETF-like,
    /// and ETF types. Options, crypto, futures, and non-US items are excluded.
    pub fn is_auto_subscribe_eligible(&self) -> bool {
        self.is_us_market
            && matches!(
                self.security_type,
                WatchlistSecurityType::Equity
                    | WatchlistSecurityType::Trust
                    | WatchlistSecurityType::Etf
            )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistSecurityType {
    Equity,
    Etf,
    Index,
    Trust,
    Unknown(i32),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IgnoredWatchlistItem {
    pub item: WatchlistItem,
    pub reason: WatchlistIgnoreReason,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistIgnoreReason {
    NonUsMarket,
    UnsupportedSecurityType,
    InvalidSecurity,
    UnsupportedGroup,
    OpendError,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistWarning {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistView {
    pub source: WatchlistSource,
    pub load_status: WatchlistLoadStatus,
    pub groups: Vec<WatchlistGroupView>,
    pub total_symbols: usize,
    pub subscribed_count: usize,
    pub warnings: Vec<WatchlistWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistGroupView {
    pub name: String,
    pub group_type: WatchlistGroupType,
    pub symbols: Vec<WatchlistSymbolView>,
    pub symbol_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistSymbolView {
    pub symbol: Security,
    pub display: SymbolDisplay,
    pub subscribed: bool,
    pub quote_status: FeedDataStatus,
    pub freshness: Option<DataFreshness>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SymbolView {
    pub symbol: Security,
    pub display: SymbolDisplay,
    pub quote: Option<QuoteView>,
    pub feed_status: SymbolFeedStatus,
    pub freshness: Option<DataFreshness>,
    pub warnings: Vec<SymbolViewWarning>,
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
pub struct CandlesView {
    pub symbol: Security,
    pub period: KlinePeriod,
    pub items: Vec<CandleView>,
    pub freshness: Option<DataFreshness>,
    pub status: FeedDataStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CandleView {
    pub time: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: i64,
    pub turnover: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimelineView {
    pub symbol: Security,
    pub items: Vec<TimelinePointView>,
    pub freshness: Option<DataFreshness>,
    pub status: FeedDataStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimelinePointView {
    pub time: String,
    pub price: String,
    pub volume: Option<i64>,
    pub avg_price: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistModifyOp {
    Add,
    Remove,
    MoveOut,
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

// ── MarketDataView types ──────────────────────────────────────────────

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

// ── WatchlistMarketDataView types ─────────────────────────────────────

/// Source of the watchlist snapshot used for a market-data view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistMarketDataViewSource {
    /// Symbols were derived from the current daemon in-memory watchlist snapshot.
    CurrentDaemonWatchlistSnapshot,
}

/// Diagnostics for a watchlist-derived market-data view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistMarketDataViewDiagnostics {
    pub watchlist_source: WatchlistMarketDataViewSource,
    pub group_name: Option<String>,
    /// Whether the named group exists in the watchlist snapshot.
    /// Always true when group_name is None (all-groups query).
    /// May be false when the named group is not found.
    pub group_found: bool,
    pub total_candidates: usize,
    pub deduped_symbols: usize,
}

/// Watchlist-derived market-data view combining snapshot and candles.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistMarketDataView {
    pub view: MarketDataView,
    pub symbol_count: usize,
    pub diagnostics: WatchlistMarketDataViewDiagnostics,
}

// ── WatchlistGroupsView types ─────────────────────────────────────────

/// Source of the watchlist snapshot used for a watchlist-group summary view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistGroupsSource {
    /// Groups were derived from the current daemon in-memory watchlist snapshot.
    CurrentDaemonWatchlistSnapshot,
}

/// One daemon-known watchlist group summary.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistGroupSummary {
    pub name: String,
    pub symbol_count: usize,
}

/// Diagnostics for a watchlist-group summary view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistGroupsDiagnostics {
    pub source: WatchlistGroupsSource,
    pub total_groups: usize,
    /// Current snapshot item count before full-Security dedup.
    pub total_symbols: usize,
    /// Current snapshot symbol count after full-Security dedup.
    pub deduped_symbols: usize,
    /// Whether group metadata is available from the current snapshot.
    /// False only for unavailable/failed snapshot metadata states.
    pub group_metadata_available: bool,
}

/// Read-only daemon watchlist-group summary view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistGroupsView {
    pub groups: Vec<WatchlistGroupSummary>,
    pub diagnostics: WatchlistGroupsDiagnostics,
}
