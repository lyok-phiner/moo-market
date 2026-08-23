//! 000P.5 — RS render-cache contract tests (failing first).
//!
//! `unchanged_rs_revision_reuses_render_model` / `unchanged_viewport_reuses_pixel_raster`
//! fail against a cache that always misses; `rs_revision_change_triggers_one_refresh`
//! and `resize_triggers_one_refresh` lock the rebuild triggers.

use super::RsRenderCache;
use crate::tui::presentation::timeline::{
    RenderPoint, RenderSegment, RsChartHeader, TimelineRenderModel,
};
use moo::Security;

fn model(plot_width: u16, plot_height: u16) -> TimelineRenderModel {
    TimelineRenderModel {
        exact_key: None,
        generation: None,
        revision: None,
        plot_width,
        plot_height,
        session_minutes: 390,
        first_index: Some(0),
        last_index: Some(389),
        future_slots_blank: false,
        y_domain: None,
        segments: vec![RenderSegment {
            points: vec![RenderPoint { x: 0.0, y: 1.0 }],
            trend: Vec::new(),
        }],
        average_segments: Vec::new(),
        reference_line: None,
        status: crate::tui::presentation::timeline::RenderStatus::None,
    }
}

fn header() -> RsChartHeader {
    RsChartHeader {
        title: "QQQ +0.12%".to_string(),
    }
}

fn symbol() -> Security {
    Security::new(moo::Market::Us, "GTLB")
}

#[test]
fn unchanged_rs_revision_reuses_render_model() {
    let mut cache = RsRenderCache::new();
    cache.insert(symbol(), 42, 0, (26, 7), model(26, 7), Some(header()));
    // Same revision + viewport: the cached model must be returned as-is.
    let entry = cache
        .get(&symbol(), 42, 0, (26, 7))
        .expect("reuse on unchanged revision");
    assert_eq!(entry.model.plot_width, 26);
    assert_eq!(entry.header.as_ref().unwrap().title, "QQQ +0.12%");
}

#[test]
fn unchanged_viewport_reuses_pixel_raster() {
    let mut cache = RsRenderCache::new();
    cache.insert(symbol(), 42, 0, (26, 7), model(26, 7), Some(header()));
    // A draw with the same data must not rebuild the raster: the model the
    // renderer draws from is the cached one (same pointer values).
    let cached = cache.get(&symbol(), 42, 0, (26, 7)).unwrap();
    assert_eq!(cached.model.segments.len(), 1);
    assert_eq!(cached.viewport, (26, 7));
}

#[test]
fn rs_revision_change_triggers_one_refresh() {
    let mut cache = RsRenderCache::new();
    cache.insert(symbol(), 42, 0, (26, 7), model(26, 7), Some(header()));
    // Revision bump (a new sample) invalidates the cache exactly once.
    assert!(
        cache.get(&symbol(), 43, 0, (26, 7)).is_none(),
        "new revision must rebuild"
    );
    cache.insert(symbol(), 43, 0, (26, 7), model(26, 7), Some(header()));
    assert!(
        cache.get(&symbol(), 43, 0, (26, 7)).is_some(),
        "after the one refresh the new revision is reused"
    );
}

#[test]
fn resize_triggers_one_refresh() {
    let mut cache = RsRenderCache::new();
    cache.insert(symbol(), 42, 0, (26, 7), model(26, 7), Some(header()));
    // Viewport change (terminal resize) invalidates the cache once.
    assert!(
        cache.get(&symbol(), 42, 0, (40, 10)).is_none(),
        "viewport change must rebuild"
    );
    cache.insert(symbol(), 42, 0, (40, 10), model(40, 10), Some(header()));
    assert!(
        cache.get(&symbol(), 42, 0, (40, 10)).is_some(),
        "post-resize model reused"
    );
}

#[test]
fn evidence_saved_once_per_revision() {
    let mut cache = RsRenderCache::new();
    cache.insert(symbol(), 42, 0, (26, 7), model(26, 7), Some(header()));
    assert!(cache.evidence_needed(&symbol(), 42));
    cache.mark_evidence_saved(&symbol(), 42);
    assert!(
        !cache.evidence_needed(&symbol(), 42),
        "evidence saved once per revision"
    );
    // A new revision needs evidence again.
    assert!(cache.evidence_needed(&symbol(), 43));
}

#[test]
fn cache_stays_bounded_by_symbols() {
    let mut cache = RsRenderCache::new();
    for i in 0..50 {
        cache.insert(
            Security::new(moo::Market::Us, format!("S{i:03}")),
            1,
            0,
            (10, 4),
            model(10, 4),
            None,
        );
    }
    // Re-inserting the same symbol replaces, never duplicates.
    cache.insert(
        Security::new(moo::Market::Us, "S001"),
        2,
        0,
        (10, 4),
        model(10, 4),
        None,
    );
    cache.insert(
        Security::new(moo::Market::Us, "S001"),
        3,
        0,
        (10, 4),
        model(10, 4),
        None,
    );
    // A group change clears all entries (init_rs_pipeline calls clear()).
    assert_eq!(cache.entries.len(), 50);
    cache.clear();
    assert_eq!(cache.entries.len(), 0);
}

#[test]
fn unchanged_revision_and_viewport_reuse_model_within_budget() {
    let mut cache = RsRenderCache::new();
    let symbol = Security::new(moo::Market::Us, "BUDGET");
    cache.insert(symbol.clone(), 7, 0, (20, 5), model(20, 5), None);
    assert!(cache.get(&symbol, 7, 0, (20, 5)).is_some());
    assert!(cache.get(&symbol, 7, 0, (21, 5)).is_none());
    assert!(cache.get(&symbol, 8, 0, (20, 5)).is_none());
}

// P201 — dual-slot: the same symbol rendered at two different viewports keeps
// independent, non-colliding entries (Slot A and Slot B of the same security
// never reuse an incompatible raster).
#[test]
fn same_symbol_two_viewports_do_not_collide() {
    let mut cache = RsRenderCache::new();
    let sym = Security::new(moo::Market::Us, "AAPH");
    cache.insert(sym.clone(), 1, 0, (60, 20), model(60, 20), None);
    cache.insert(sym.clone(), 1, 0, (30, 20), model(30, 20), None);
    // Both viewport entries are independently addressable.
    assert!(cache.get(&sym, 1, 0, (60, 20)).is_some());
    assert!(cache.get(&sym, 1, 0, (30, 20)).is_some());
    assert!(cache.get(&sym, 1, 0, (40, 20)).is_none());
}

// P202 — different symbols at the SAME viewport must never cross-return each
// other's model (get X must not return Y's artifact and vice versa).
#[test]
fn same_viewport_different_symbols_are_isolated() {
    let x = Security::new(moo::Market::Us, "AAPL");
    let y = Security::new(moo::Market::Us, "MSFT");
    let mut cache = RsRenderCache::new();
    cache.insert(x.clone(), 1, 0, (60, 20), model(60, 20), None);
    cache.insert(y.clone(), 1, 0, (60, 20), model(60, 20), None);
    assert!(cache.get(&x, 1, 0, (60, 20)).is_some());
    assert!(cache.get(&y, 1, 0, (60, 20)).is_some());
    // Different symbols are keyed separately even at the same viewport.
    assert!(cache
        .get(&Security::new(moo::Market::Us, "NOPE"), 1, 0, (60, 20))
        .is_none());
}
