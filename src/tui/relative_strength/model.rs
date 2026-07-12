use crate::Security;
use std::collections::VecDeque;

use super::config::RelativeStrengthConfig;

/// Typed trading date (New York session convention).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TradingDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// A regular-session minute identified by date and index (0 = 09:30, 389 = 15:59).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionMinute {
    pub trading_date: TradingDate,
    pub minute_index: u16,
}

/// Eleven-level heat scale for relative strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeatLevel {
    Neg5,
    Neg4,
    Neg3,
    Neg2,
    Neg1,
    Neutral,
    Pos1,
    Pos2,
    Pos3,
    Pos4,
    Pos5,
}

impl HeatLevel {
    pub fn to_i8(self) -> i8 {
        match self {
            Self::Neg5 => -5,
            Self::Neg4 => -4,
            Self::Neg3 => -3,
            Self::Neg2 => -2,
            Self::Neg1 => -1,
            Self::Neutral => 0,
            Self::Pos1 => 1,
            Self::Pos2 => 2,
            Self::Pos3 => 3,
            Self::Pos4 => 4,
            Self::Pos5 => 5,
        }
    }
}

/// Quality classification for a completed cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellQuality {
    Complete,
    StaleSymbol,
    StaleBenchmark,
    MissingSymbol,
    MissingBenchmark,
}

/// A single immutable completed minute cell.
#[derive(Debug, Clone, PartialEq)]
pub struct RelativeStrengthCell {
    pub minute: SessionMinute,
    pub value_pp: Option<f64>,
    pub level: Option<HeatLevel>,
    pub quality: CellQuality,
}

/// A parsed quote sample from live data.
#[derive(Debug, Clone)]
pub struct QuoteSample {
    pub trading_date: TradingDate,
    pub session_minute: Option<SessionMinute>,
    pub exchange_time_secs: u64,
    pub open_price: f64,
    pub last_price: f64,
}

/// Per-symbol state tracked by the engine.
#[derive(Debug, Clone)]
pub struct SymbolRelativeStrengthState {
    pub symbol: Security,
    pub latest_sample: Option<QuoteSample>,
    pub completed: VecDeque<RelativeStrengthCell>,
    pub provisional_cell: Option<RelativeStrengthCell>,
}

/// The pure domain engine — no App, IPC, daemon, or rendering dependencies.
#[derive(Debug, Clone)]
pub struct RelativeStrengthEngine {
    pub config: RelativeStrengthConfig,
    pub benchmark: Security,
    pub benchmark_open: Option<f64>,
    pub benchmark_latest_sample: Option<QuoteSample>,
    pub symbols: std::collections::HashMap<Security, SymbolRelativeStrengthState>,
    pub session: Option<TradingSessionState>,
    pub frozen: bool,
}

#[derive(Debug, Clone)]
pub struct TradingSessionState {
    pub trading_date: TradingDate,
    pub latest_completed_index: Option<u16>,
}

/// Prepared render model — calculation-free.
#[derive(Debug, Clone)]
pub struct RelativeStrengthHeatStrip {
    pub visible_cells: Vec<HeatRenderCell>,
    pub latest_value_pp: Option<f64>,
    pub latest_quality: Option<CellQuality>,
}

/// A single cell prepared for rendering.
#[derive(Debug, Clone, Copy)]
pub struct HeatRenderCell {
    pub level: Option<HeatLevel>,
    pub quality: CellQuality,
    pub provisional: bool,
    pub is_gap: bool,
}
