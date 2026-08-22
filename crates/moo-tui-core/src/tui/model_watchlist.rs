//! Dashboard/watchlist presentation models.
//!
//! These are TUI-owned display values built from accepted daemon IPC views and
//! updated by the App's live-event application path. They are not IPC or domain
//! DTOs and remain re-exported through `tui::model` for compatibility.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveRowState {
    Pending,
    Live,
    Unavailable,
    Error,
}

impl LiveRowState {
    pub fn as_str(self) -> &'static str {
        match self {
            LiveRowState::Pending => "pending",
            LiveRowState::Live => "live",
            LiveRowState::Unavailable => "unavailable",
            LiveRowState::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WatchlistTableRow {
    pub security: moo::Security,
    pub symbol: String,
    pub last: String,
    pub change: String,
    pub change_rate: String,
    pub snapshot_source: String,
    pub min3: String,
    pub min15: String,
    pub min60: String,
    pub errors: String,
    pub live_state: LiveRowState,
    /// R3M-004 — valid Rolling 3-Minute percentage from `SymbolView`.
    /// `None` = no valid value yet; never synthesized to zero.
    pub rolling_3m_pct: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataState {
    Ok,
    Partial,
    Empty,
    Error,
}

impl DataState {
    pub fn as_str(self) -> &'static str {
        match self {
            DataState::Ok => "ok",
            DataState::Partial => "partial",
            DataState::Empty => "empty",
            DataState::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandleDetailRow {
    pub period: String,
    pub bars: String,
    pub status: String,
    pub latest_time: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSymbolDetail {
    pub security: moo::Security,
    pub symbol: String,
    pub name: String,
    pub snapshot: String,
    pub snapshot_source: String,
    pub last: String,
    pub change: String,
    pub change_rate: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub prev_close: String,
    pub volume: String,
    pub turnover: String,
    pub turnover_rate: String,
    pub amplitude: String,
    pub updated_at: String,
    pub candles: Vec<CandleDetailRow>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSummary {
    pub connection: String,
    pub subscription_count: String,
    pub subscriber_count: String,
    pub startup_feed: String,
    pub last_refresh: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedViewModel {
    pub membership_generation: Option<u64>,
    pub rows: Vec<WatchlistTableRow>,
    pub details: Vec<SelectedSymbolDetail>,
    pub status: StatusSummary,
    pub data_state: DataState,
    pub empty_message: Option<String>,
}

impl LoadedViewModel {
    pub fn selected_detail(&self, index: usize) -> Option<&SelectedSymbolDetail> {
        self.details.get(index)
    }
}
