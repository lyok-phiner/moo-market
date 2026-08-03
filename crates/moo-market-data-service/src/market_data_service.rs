//! Unified daemon-private Market Data Service product/session ownership (S5).
//!
//! Legacy quote/timeline/candle stores remain their existing runtime read
//! authority. This core consolidates Product registry, validation cache, and
//! resident session cache ownership for strict dual-run migration.

use std::collections::BTreeMap;

pub struct MarketDataService {
    pub product_registry: moo_domain::CanonicalProductRegistry,
    pub product_timeline_cache:
        moo_domain::CanonicalProductCache<moo_domain::CanonicalProductPayload>,
    pub resident_session_cache:
        moo_domain::ResidentSessionCache<moo_domain::CanonicalProductPayload>,
    /// Bounded post-snapshot Product updates; this is request/reply replay,
    /// not a second daemon event stream.
    pub resident_replay: moo_domain::ResidentReplayJournal<moo_domain::CanonicalProductPayload>,
    /// Bounded identity/revision state for daemon-generated completed K_1M bars.
    pub minute_bar_ledger: BTreeMap<moo_domain::ProductId, (moo_domain::OneMinuteBar, u64)>,
    pub minute_bar_revision: u64,
    /// Last mutable K_1M candle per symbol; a later push completes it.
    pub minute_bar_pending: BTreeMap<moo::Security, moo::CandleView>,
}

impl Default for MarketDataService {
    fn default() -> Self {
        Self {
            product_registry: moo_domain::CanonicalProductRegistry::default(),
            product_timeline_cache: moo_domain::CanonicalProductCache::new(512),
            resident_session_cache: moo_domain::ResidentSessionCache::new(4_096),
            resident_replay: moo_domain::ResidentReplayJournal::new(4_096),
            minute_bar_ledger: BTreeMap::new(),
            minute_bar_revision: 0,
            minute_bar_pending: BTreeMap::new(),
        }
    }
}
