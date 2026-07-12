use crate::Security;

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

    pub fn from_i8(level: i8) -> Self {
        match level {
            -5 => Self::Neg5,
            -4 => Self::Neg4,
            -3 => Self::Neg3,
            -2 => Self::Neg2,
            -1 => Self::Neg1,
            0 => Self::Neutral,
            1 => Self::Pos1,
            2 => Self::Pos2,
            3 => Self::Pos3,
            4 => Self::Pos4,
            5 => Self::Pos5,
            _ => Self::Neutral,
        }
    }
}

/// Quality classification for a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellQuality {
    Complete,
    MissingSymbol,
    MissingBenchmark,
    MissingBoth,
    Blank,
}

/// A single immutable minute cell.
#[derive(Debug, Clone, PartialEq)]
pub struct RelativeStrengthCell {
    pub minute: SessionMinute,
    pub value_pp: Option<f64>,
    pub level: Option<HeatLevel>,
    pub quality: CellQuality,
}

/// A normalized minute candle from K_1M data.
#[derive(Debug, Clone, PartialEq)]
pub struct MinuteCandle {
    pub security: Security,
    pub trading_date: TradingDate,
    pub minute_index: u16,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: Option<u64>,
    pub is_blank: bool,
}

/// Per-symbol state tracked by the engine.
#[derive(Debug, Clone)]
pub struct SymbolRelativeStrengthState {
    pub candles: [Option<MinuteCandle>; 390],
    pub cells: [Option<RelativeStrengthCell>; 390],
}

/// The pure domain engine — no App, IPC, daemon, or rendering dependencies.
#[derive(Debug, Clone)]
pub struct RelativeStrengthEngine {
    pub config: RelativeStrengthConfig,
    pub trading_date: Option<TradingDate>,
    pub benchmark: Security,
    pub benchmark_open: Option<f64>,
    pub benchmark_candles: [Option<MinuteCandle>; 390],
    pub symbols: std::collections::HashMap<Security, SymbolRelativeStrengthState>,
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
    pub is_gap: bool,
}
