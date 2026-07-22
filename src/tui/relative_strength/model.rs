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

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RelativeStrengthWindows {
    pub current_pp: Option<f64>,
    pub rs_1m_pp: Option<f64>,
    pub rs_5m_pp: Option<f64>,
    pub rs_15m_pp: Option<f64>,
    pub rs_30m_pp: Option<f64>,
    pub rs_60m_pp: Option<f64>,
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

#[derive(Debug, Clone)]
pub struct RelativeStrengthSeries {
    pub visible_cells: Vec<RsSeriesPoint>,
    pub latest_value_pp: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct RsSeriesPoint {
    pub value_pp: Option<f64>,
    pub quality: CellQuality,
    pub is_gap: bool,
}
