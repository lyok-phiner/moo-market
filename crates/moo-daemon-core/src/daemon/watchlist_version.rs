//! 000S.18 — the watchlist membership publication is a shared domain contract
//! owned by moo_domain; this module re-exports it for daemon-local callers.

pub use moo_domain::{WatchlistMembershipPublication, WatchlistPublicationSource};
