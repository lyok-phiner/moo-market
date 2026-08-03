//! RS1m Phase 10.A — Watchlist Runtime Foundation.
//!
//! Production watchlist engine consuming RS1m core data through read-only
//! DataProvider. No direct RSStore access.

pub mod manager;
pub mod ranking;
pub mod scanner;
pub mod service;
pub use ranking::{RankedEntry, RankingEngine, RankingResult};
pub use service::{WatchlistEntry, WatchlistService, WatchlistSnapshot};
