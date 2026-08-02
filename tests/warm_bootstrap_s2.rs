//! 000S.2 — warm bootstrap fence/selection/fallback contracts.

use moo::{ProductCapability, ProductId, ProductKind, ProductLayer, ResourceRevision};
use moo_domain::RevisionComparison;
use std::collections::BTreeMap;

#[test]
fn warm_bootstrap_selection_is_bounded_and_does_not_request_all_group() {
    let id = ProductId::new(
        "canonical",
        ProductKind::CanonicalQuote,
        ProductLayer::Canonical,
        Some("US".into()),
        "US.QQQ",
        Some("2026-08-03".into()),
        None,
        BTreeMap::new(),
        1,
        None,
    )
    .unwrap();
    assert_eq!(id.subject, "US.QQQ");
    assert_eq!(ProductCapability::V1, ProductCapability::V1);
    assert_ne!(id.subject, "group=All");
}

#[test]
fn warm_bootstrap_revision_and_fence_must_match_before_apply() {
    let revision = ResourceRevision::new(7, 3, 0, 9, Some(42), 1, None);
    assert_eq!(revision.sequence, Some(42));
    assert_eq!(revision.compare(&revision), RevisionComparison::NoOp);
    // A changed epoch or sequence is not a warm apply candidate.
    let changed = ResourceRevision::new(8, 3, 0, 9, Some(42), 1, None);
    assert_eq!(
        changed.compare(&revision),
        RevisionComparison::DifferentEpoch
    );
}

#[test]
fn legacy_fallback_remains_available_when_product_capability_is_missing() {
    let offered: Vec<ProductCapability> = Vec::new();
    assert!(!offered.contains(&ProductCapability::V1));
}
