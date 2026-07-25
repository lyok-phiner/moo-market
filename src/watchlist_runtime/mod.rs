//! RS1m Phase 10.A — Watchlist Runtime Foundation.
//!
//! Production watchlist engine consuming RS1m core data through read-only
//! DataProvider. No direct RSStore access.

pub mod service;
pub use service::{WatchlistEntry, WatchlistService, WatchlistSnapshot};
