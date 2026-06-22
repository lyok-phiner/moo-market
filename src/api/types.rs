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
