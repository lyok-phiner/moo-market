use moo_domain::{CandlesView, SymbolView, TimelineView, WatchlistSnapshot, WatchlistView};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WarmBootstrapSnapshot {
    pub daemon_epoch: u64,
    pub source_generation: u64,
    pub session_identity: String,
    pub sequence_fence: u64,
    pub membership_version: u64,
    pub status: super::DaemonStatus,
    pub watchlist: WatchlistView,
    pub membership: WatchlistSnapshot,
    pub symbol_views: Vec<SymbolView>,
    pub timeline_views: Vec<TimelineView>,
    pub candles_views: Vec<CandlesView>,
    pub represented_date: String,
    pub estimated_payload_bytes: usize,
}
