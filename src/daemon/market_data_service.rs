//! Unified daemon-private Market Data Service product/session ownership (S5).
//!
//! Legacy quote/timeline/candle stores remain their existing runtime read
//! authority. This core consolidates Product registry, validation cache, and
//! resident session cache ownership for strict dual-run migration.

pub(super) struct MarketDataService {
    pub(super) product_registry: moo_domain::CanonicalProductRegistry,
    pub(super) product_timeline_cache:
        moo_domain::CanonicalProductCache<moo_domain::CanonicalProductPayload>,
    pub(super) resident_session_cache:
        moo_domain::ResidentSessionCache<moo_domain::CanonicalProductPayload>,
}

impl Default for MarketDataService {
    fn default() -> Self {
        Self {
            product_registry: moo_domain::CanonicalProductRegistry::default(),
            product_timeline_cache: moo_domain::CanonicalProductCache::new(512),
            resident_session_cache: moo_domain::ResidentSessionCache::new(4_096),
        }
    }
}
