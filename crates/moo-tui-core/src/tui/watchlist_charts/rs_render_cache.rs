//! Per-symbol RS render-model cache (GOV-018 repair).
//!
//! One entry per Security; viewport stored inside the entry.
//! A new viewport for the same Security replaces the previous entry.
//!
//! Contract:
//! - unchanged completed_revision + live_output_revision + viewport ⇒ reuse
//!   cached model AND title (no series/model rebuild);
//! - any of those changing ⇒ rebuild exactly once, then reuse;
//! - evidence PNG saved at most once per completed revision.

use std::collections::HashMap;

use ratatui::text::Line;

use crate::tui::presentation::timeline::{RsChartHeader, TimelineRenderModel};
use moo::Security;

/// One cached Security's render artifacts (at most one entry per Security).
#[derive(Debug, Clone)]
pub(crate) struct RsRenderCacheEntry {
    /// Completed DaySeries revision at build time.
    pub completed_revision: u64,
    /// Live-output projection revision at build time.
    pub live_output_revision: u64,
    /// Effective pixel-area viewport used to build the render model.
    pub viewport: (u16, u16),
    pub model: TimelineRenderModel,
    /// RSTTL title line derived from the same canonical series as the model.
    pub title_line: Option<Line<'static>>,
    /// Revision the evidence frame was last rasterized for (u64::MAX = none).
    pub evidence_revision: u64,
}

/// Legacy alias for backward compatibility with existing test helpers.
pub type LegacyHeader = Option<RsChartHeader>;

#[derive(Debug, Default)]
pub(crate) struct RsRenderCache {
    entries: HashMap<Security, RsRenderCacheEntry>,
}

impl RsRenderCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// Return the cached entry iff all validity fields match.
    pub fn get(
        &self,
        security: &Security,
        completed_revision: u64,
        live_output_revision: u64,
        viewport: (u16, u16),
    ) -> Option<&RsRenderCacheEntry> {
        self.entries.get(security).filter(|entry| {
            entry.completed_revision == completed_revision
                && entry.live_output_revision == live_output_revision
                && entry.viewport == viewport
        })
    }

    /// Insert/replace the entry for this Security (one entry per Security).
    #[allow(clippy::too_many_arguments)]
    pub fn insert(
        &mut self,
        security: Security,
        completed_revision: u64,
        live_output_revision: u64,
        viewport: (u16, u16),
        model: TimelineRenderModel,
        title_line: Option<Line<'static>>,
    ) {
        self.entries.insert(
            security.clone(),
            RsRenderCacheEntry {
                completed_revision,
                live_output_revision,
                viewport,
                model,
                title_line,
                evidence_revision: u64::MAX,
            },
        );
    }

    /// Whether the evidence frame still needs rasterizing for this revision.
    pub fn evidence_needed(&self, security: &Security, revision: u64) -> bool {
        self.entries
            .get(security)
            .is_some_and(|entry| entry.evidence_revision != revision)
    }

    /// Record that the evidence frame was saved for this revision.
    pub fn mark_evidence_saved(&mut self, security: &Security, revision: u64) {
        if let Some(entry) = self.entries.get_mut(security) {
            entry.evidence_revision = revision;
        }
    }

    pub fn clear_symbol(&mut self, symbol: &Security) {
        self.entries.remove(symbol);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
#[path = "rs_render_cache_tests.rs"]
mod rs_render_cache_tests;
