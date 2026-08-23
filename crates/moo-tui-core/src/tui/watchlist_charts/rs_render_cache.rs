//! Per-symbol RS render-model cache.
//!
//! The RS panel rebuilds `RSIntradaySeries` + `TimelineRenderModel` for every
//! visible row on every draw. With live data flowing this is a per-frame
//! rebuild of a 390-point curve even when the snapshot revision and viewport
//! are unchanged — the redraw/reraster repetition behind sustained CPU use.
//!
//! Contract (000P.5):
//! - unchanged snapshot revision + unchanged viewport ⇒ reuse the cached
//!   model and header (no series/model rebuild, no evidence raster);
//! - revision or viewport change ⇒ rebuild exactly once, then reuse;
//! - evidence (pixel PNG) is saved at most once per revision.

use std::collections::HashMap;

use crate::tui::presentation::timeline::{RsChartHeader, TimelineRenderModel};
use moo::Security;

/// One cached row's render artifacts, keyed by snapshot revision + viewport.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RsRenderCacheEntry {
    pub revision: u64,
    pub live_output_revision: u64,
    pub viewport: (u16, u16),
    pub model: TimelineRenderModel,
    pub header: Option<RsChartHeader>,
    /// Revision the evidence frame was last rasterized for (u64::MAX = none).
    pub evidence_revision: u64,
}

#[derive(Debug, Default)]
pub(crate) struct RsRenderCache {
    /// Keyed by (Security, viewport) so each visible slot owns an independent
    /// entry — P201: the same symbol rendered at two different slot sizes must
    /// not overwrite itself (no cache thrash) and different symbols are keyed
    /// separately.
    entries: HashMap<(Security, (u16, u16)), RsRenderCacheEntry>,
}

impl RsRenderCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// Return the cached entry when revision + viewport are unchanged.
    pub fn get(
        &self,
        symbol: &Security,
        revision: u64,
        live_output_revision: u64,
        viewport: (u16, u16),
    ) -> Option<&RsRenderCacheEntry> {
        self.entries
            .get(&(symbol.clone(), viewport))
            .filter(|entry| {
                entry.revision == revision
                    && entry.live_output_revision == live_output_revision
                    && entry.viewport == viewport
            })
    }

    /// Store a freshly built model (rebuilt on a revision/viewport change).
    #[allow(clippy::too_many_arguments)]
    pub fn insert(
        &mut self,
        symbol: Security,
        revision: u64,
        live_output_revision: u64,
        viewport: (u16, u16),
        model: TimelineRenderModel,
        header: Option<RsChartHeader>,
    ) {
        self.entries.insert(
            (symbol, viewport),
            RsRenderCacheEntry {
                revision,
                live_output_revision,
                viewport,
                model,
                header,
                evidence_revision: u64::MAX,
            },
        );
    }

    /// Whether the evidence frame still needs rasterizing for this revision.
    pub fn evidence_needed(&self, symbol: &Security, revision: u64) -> bool {
        self.entries
            .iter()
            .filter(|((sym, _), _)| sym == symbol)
            .any(|(_, entry)| entry.evidence_revision != revision)
    }

    /// Record that the evidence frame was saved for this revision.
    pub fn mark_evidence_saved(&mut self, symbol: &Security, revision: u64) {
        for (_, entry) in self
            .entries
            .iter_mut()
            .filter(|((sym, _), _)| sym == symbol)
        {
            entry.evidence_revision = revision;
        }
    }

    pub fn clear_symbol(&mut self, symbol: &Security) {
        self.entries.retain(|(sym, _), _| sym != symbol);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
#[path = "rs_render_cache_tests.rs"]
mod tests;
