use super::*;
use moo::{Market, Security};

fn symbol() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn vp() -> (u16, u16) {
    (26, 7)
}

#[test]
fn hit_on_same_generation_and_viewport() {
    let mut cache = RsRenderCache::new();
    let s = symbol();
    cache.insert(s.clone(), 42, 0, vp(), test_model(), None);
    assert!(cache.get(&s, 42, 0, vp()).is_some());
}

#[test]
fn completed_revision_change_misses() {
    let mut cache = RsRenderCache::new();
    let s = symbol();
    cache.insert(s.clone(), 42, 0, vp(), test_model(), None);
    assert!(cache.get(&s, 43, 0, vp()).is_none());
}

#[test]
fn live_output_revision_change_misses() {
    let mut cache = RsRenderCache::new();
    let s = symbol();
    cache.insert(s.clone(), 42, 0, vp(), test_model(), None);
    assert!(cache.get(&s, 42, 1, vp()).is_none(), "live rev bump = miss");
}

#[test]
fn viewport_change_misses() {
    let mut cache = RsRenderCache::new();
    let s = symbol();
    cache.insert(s.clone(), 42, 0, vp(), test_model(), None);
    assert!(cache.get(&s, 42, 0, (40, 10)).is_none());
}

#[test]
fn reinsert_replaces_entry() {
    let mut cache = RsRenderCache::new();
    let s = symbol();
    cache.insert(s.clone(), 42, 0, vp(), test_model(), None);
    cache.insert(s.clone(), 43, 0, vp(), test_model(), None);
    assert!(cache.get(&s, 43, 0, vp()).is_some());
    assert!(cache.get(&s, 42, 0, vp()).is_none());
}

#[test]
fn securities_are_isolated() {
    let mut cache = RsRenderCache::new();
    let a = Security::new(Market::Us, "AAA");
    let b = Security::new(Market::Us, "BBB");
    cache.insert(a.clone(), 1, 0, vp(), test_model(), None);
    cache.insert(b.clone(), 2, 0, vp(), test_model(), None);
    assert!(cache.get(&a, 1, 0, vp()).is_some());
    assert!(cache.get(&b, 2, 0, vp()).is_some());
    cache.clear_symbol(&a);
    assert!(cache.get(&a, 1, 0, vp()).is_none());
    assert!(cache.get(&b, 2, 0, vp()).is_some());
}

#[test]
fn gov045b_changed_other_generation_preserves_y_hit() {
    let mut cache = RsRenderCache::new();
    let x = Security::new(Market::Us, "AAA");
    let y = Security::new(Market::Us, "BBB");
    cache.insert(x.clone(), 1, 0, vp(), test_model(), None);
    cache.insert(y.clone(), 2, 3, vp(), test_model(), None);
    cache.insert(x.clone(), 4, 1, vp(), test_model(), None);
    assert!(cache.get(&x, 4, 1, vp()).is_some());
    assert!(cache.get(&y, 2, 3, vp()).is_some());
    cache.clear_symbol(&x);
    assert!(cache.get(&y, 2, 3, vp()).is_some());
}

#[test]
fn gov045b_evidence_revision_is_separate_from_model_validity() {
    let mut cache = RsRenderCache::new();
    let s = symbol();
    cache.insert(s.clone(), 42, 7, vp(), test_model(), None);
    assert!(cache.get(&s, 42, 7, vp()).is_some());
    assert!(cache.evidence_needed(&s, 100));
    cache.mark_evidence_saved(&s, 100);
    assert!(!cache.evidence_needed(&s, 100));
    assert!(cache.get(&s, 42, 7, vp()).is_some());
    assert!(cache.evidence_needed(&s, 101));
}

fn test_model() -> crate::tui::presentation::timeline::TimelineRenderModel {
    crate::tui::presentation::timeline::TimelineRenderModel {
        exact_key: None,
        generation: None,
        revision: None,
        plot_width: 26,
        plot_height: 7,
        session_minutes: 130,
        first_index: Some(0),
        last_index: Some(1),
        future_slots_blank: false,
        y_domain: None,
        segments: Vec::new(),
        average_segments: Vec::new(),
        reference_line: None,
        status: crate::tui::presentation::timeline::RenderStatus::None,
    }
}
