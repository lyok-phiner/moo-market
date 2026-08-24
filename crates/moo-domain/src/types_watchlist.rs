use super::types::{DataFreshness, FeedDataStatus, MarketDataView, Security, SymbolDisplay};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistModifyOp {
    Add,
    Remove,
    MoveOut,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WatchlistGroupName(String);

impl WatchlistGroupName {
    pub fn new(value: impl Into<String>) -> Result<Self, crate::DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(crate::DomainError::WatchlistInvalidGroupName);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for WatchlistGroupName {
    type Error = crate::DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<WatchlistGroupName> for String {
    fn from(value: WatchlistGroupName) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchlistGroupFilter {
    Custom,
    System,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchlistModifyOperation {
    Add,
    Delete,
    MoveOut,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetWatchlistGroupsResult {
    pub groups: Vec<WatchlistGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetWatchlistSecuritiesResult {
    pub group_name: WatchlistGroupName,
    pub securities: Vec<WatchlistItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModifyWatchlistRequest {
    pub group_name: WatchlistGroupName,
    pub operation: WatchlistModifyOperation,
    pub symbols: Vec<Security>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModifyWatchlistResult {
    pub group_name: WatchlistGroupName,
    pub operation: WatchlistModifyOperation,
    pub symbols: Vec<Security>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchlistMoveDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchlistReorderOutcome {
    Succeeded,
    SucceededAfterReconnectVerification,
    FailedUnchanged,
    FailedRolledBack,
    FailedRemoteDiverged,
    FailedUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistMutationFence {
    pub daemon_epoch: u64,
    pub mutation_id: u64,
    pub base_membership_generation: u64,
    pub confirmed_membership_generation: u64,
    pub base_connection_generation: u64,
    /// Connection lifecycle generation current when the mutation was locally
    /// confirmed. This is a freshness/fencing value, not a MOOMOO transaction
    /// ID or a claim that every underlying request used this generation.
    pub confirmed_connection_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistReorderResult {
    pub transaction_id: u64,
    pub group_name: WatchlistGroupName,
    pub moved_security: Security,
    pub direction: WatchlistMoveDirection,
    pub old_index: usize,
    pub new_index: usize,
    pub outcome: WatchlistReorderOutcome,
    pub confirmed_order: Vec<Security>,
    /// Connection lifecycle generation current when the successful reorder was
    /// locally confirmed. For this multi-request operation, this does not imply
    /// that MoveOut and Add executed on the same generation, and it is not a
    /// MOOMOO remote transaction ID.
    pub confirmed_connection_generation: Option<u64>,
    pub read_request_count: u32,
    pub write_request_count: u32,
    pub error_category: Option<String>,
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
