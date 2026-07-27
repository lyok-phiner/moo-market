//! RS-ARCH-004 — Private RsEngine
//!
//! Owns all mutable RS domain state. Runtime delegates to this engine.
//! No external mutation of engine internals.

use moo_domain::{SessionCache, Symbol};

use crate::bar_aggregator::BarAggregator;
use crate::rs_pipeline::IncrementalRSUpdatePipeline;
use crate::rs_store::RSStore;

/// Private RS engine. Owns all mutable RS domain objects.
pub(crate) struct RsEngine {
    pub session_cache: Option<SessionCache>,
    pub aggregator: Option<BarAggregator>,
    pub rs_store: RSStore,
    pub tracked_symbols: Vec<(Symbol, Symbol)>,
    pub incremental_pipeline: IncrementalRSUpdatePipeline,
    pub computed_pairs: std::collections::BTreeSet<(String, String, u16)>,
}

impl RsEngine {
    pub(crate) fn new() -> Self {
        Self {
            session_cache: None,
            aggregator: None,
            rs_store: RSStore::new(),
            tracked_symbols: Vec::new(),
            incremental_pipeline: IncrementalRSUpdatePipeline,
            computed_pairs: std::collections::BTreeSet::new(),
        }
    }
}
