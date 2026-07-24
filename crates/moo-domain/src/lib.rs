#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    WatchlistInvalidGroupName,
    InvalidSymbol { value: String },
    InvalidBar { reason: &'static str },
    InvalidBenchmark { value: String },
    BenchmarkNotInEtf25 { value: String },
    InvalidDefaultBenchmark { value: String },
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WatchlistInvalidGroupName => write!(f, "watchlist group name must not be empty"),
            Self::InvalidSymbol { value } => write!(f, "invalid symbol: {value:?}"),
            Self::InvalidBar { reason } => write!(f, "invalid one-minute bar: {reason}"),
            Self::InvalidBenchmark { value } => write!(f, "invalid benchmark symbol: {value:?}"),
            Self::BenchmarkNotInEtf25 { value } => {
                write!(f, "benchmark is not in ETF25: {value:?}")
            }
            Self::InvalidDefaultBenchmark { value } => {
                write!(f, "invalid default benchmark: {value:?}")
            }
        }
    }
}
impl std::error::Error for DomainError {}

mod benchmark_registry;
mod etf25;
mod rs1m;
mod types;
mod types_candles;
mod types_quotes;
mod types_us_industry;
mod types_watchlist;

pub use benchmark_registry::BenchmarkRegistry;
pub use etf25::ETF25;
pub use rs1m::*;
pub use types::*;
pub use types_us_industry::*;
