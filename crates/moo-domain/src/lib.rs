#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    WatchlistInvalidGroupName,
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WatchlistInvalidGroupName => write!(f, "watchlist group name must not be empty"),
        }
    }
}
impl std::error::Error for DomainError {}

mod types;
mod types_candles;
mod types_quotes;
mod types_us_industry;
mod types_watchlist;

pub use types::*;
pub use types_us_industry::*;
