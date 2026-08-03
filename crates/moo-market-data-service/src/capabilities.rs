//! 000S.20 — narrow daemon capability contracts (bootstrap).
//!
//! Only `ResidentManifestCapability` is implemented this phase; all other S19
//! capability clusters remain planned.

use std::pin::Pin;

use moo_domain::{CanonicalProductPayload, ResidentManifest, ResidentReplay};

/// The resident manifest snapshot result (registered domain contracts).
pub type ResidentManifestSnapshot = (
    ResidentManifest<CanonicalProductPayload>,
    u64,
    ResidentReplay<CanonicalProductPayload>,
);

/// The resident manifest snapshot capability: one cohesive method family
/// returning only registered domain contracts. Implemented by the market-data
/// service adapter.
pub trait ResidentManifestCapability: Send + Sync {
    fn resident_manifest_snapshot(
        &self,
        after_sequence: Option<u64>,
    ) -> Pin<Box<dyn std::future::Future<Output = ResidentManifestSnapshot> + Send + '_>>;
}

/// MarketData Views capability (000S.24): the market-data views IPC cluster's
/// compile-cluster need. This phase migrates exactly the two handlers
/// relocated from the Watchlist cluster in 000S.23 (GetSymbolView,
/// GetWatchlistMarketDataView). Returns registered domain contracts only
/// (SymbolView, WatchlistMarketDataView in moo-domain). No watchlist/
/// subscription/status logic; no timeline methods (TimelineCapability is a
/// separate planned cluster).
pub trait MarketDataViewsCapability: Send + Sync {
    fn symbol_view(
        &self,
        security: moo_domain::Security,
    ) -> Pin<Box<dyn std::future::Future<Output = moo_domain::SymbolView> + Send + '_>>;
    fn get_watchlist_market_data_view(
        &self,
        group_name: Option<String>,
        periods: Vec<moo::KlinePeriod>,
    ) -> Pin<Box<dyn std::future::Future<Output = moo_domain::WatchlistMarketDataView> + Send + '_>>;
}
