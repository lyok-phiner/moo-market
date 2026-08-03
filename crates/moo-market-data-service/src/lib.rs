//! moo-market-data-service (000S.15): the daemon's Market Data Service core.
//!
//! Owns the MarketDataService state: Canonical Product registry, validation
//! cache, Resident Session Cache, replay journal, and the Canonical MinuteBar
//! producer with its quote/timeline/K1M/membership mirrors and session
//! promotion/rollover primitives. It is a pure cache/read layer: it never
//! fetches OpenD and has no process-lifecycle or TUI dependency.

mod capabilities;
mod market_data_service;
mod service_resident_minutebar;
mod service_resident_session_cache;

pub use capabilities::{
    MarketDataViewsCapability, ResidentManifestCapability, TimelineProviderCapability,
};
pub use market_data_service::MarketDataService;
