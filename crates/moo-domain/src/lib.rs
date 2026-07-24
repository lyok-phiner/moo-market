#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    WatchlistInvalidGroupName,
    InvalidSymbol {
        value: String,
    },
    InvalidBar {
        reason: &'static str,
    },
    InvalidOneMinuteBar {
        reason: &'static str,
    },
    InvalidBenchmark {
        value: String,
    },
    BenchmarkNotInEtf25 {
        value: String,
    },
    InvalidDefaultBenchmark {
        value: String,
    },
    MismatchedMinute {
        tracked: crate::UtcMillis,
        benchmark: crate::UtcMillis,
    },
    SameTrackedAndBenchmarkSymbol {
        symbol: crate::Symbol,
    },
    NonFiniteRs1mValue,
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WatchlistInvalidGroupName => write!(f, "watchlist group name must not be empty"),
            Self::InvalidSymbol { value } => write!(f, "invalid symbol: {value:?}"),
            Self::InvalidBar { reason } => write!(f, "invalid one-minute bar: {reason}"),
            Self::InvalidOneMinuteBar { reason } => write!(f, "invalid one-minute bar: {reason}"),
            Self::InvalidBenchmark { value } => write!(f, "invalid benchmark symbol: {value:?}"),
            Self::BenchmarkNotInEtf25 { value } => {
                write!(f, "benchmark is not in ETF25: {value:?}")
            }
            Self::InvalidDefaultBenchmark { value } => {
                write!(f, "invalid default benchmark: {value:?}")
            }
            Self::MismatchedMinute { tracked, benchmark } => write!(
                f,
                "mismatched minute: tracked={} benchmark={}",
                tracked.as_unix_millis(),
                benchmark.as_unix_millis()
            ),
            Self::SameTrackedAndBenchmarkSymbol { symbol } => {
                write!(f, "tracked and benchmark symbols are identical: {symbol}")
            }
            Self::NonFiniteRs1mValue => write!(f, "RS1m value is not finite"),
        }
    }
}
impl std::error::Error for DomainError {}

mod benchmark_registry;
mod etf25;
mod rs1m;
mod rs1m_calculator;
mod types;
mod types_candles;
mod types_quotes;
mod types_us_industry;
mod types_watchlist;

pub use benchmark_registry::BenchmarkRegistry;
pub use etf25::ETF25;
pub use rs1m::*;
pub use rs1m_calculator::{calculate_rs1m, Rs1mCalculator};
pub use types::*;
pub use types_us_industry::*;
