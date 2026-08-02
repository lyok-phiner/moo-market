//! 000R.2 — frozen Product core type contract tests.

use std::collections::BTreeMap;

use moo_domain::{
    CalculationIdentity, ProductId, ProductKind, ProductLayer, ProductState, ResourceRevision,
    RevisionComparison,
};

fn id() -> ProductId {
    ProductId::new(
        "derived",
        ProductKind::Rs1m,
        ProductLayer::Derived,
        Some("US".into()),
        "US.AAPL:US.QQQ",
        Some("2026-08-03".into()),
        Some("1m".into()),
        BTreeMap::from([("session".into(), "regular".into())]),
        1,
        Some(CalculationIdentity::new("rs1m", "v1").unwrap()),
    )
    .unwrap()
}

#[test]
fn product_id_is_deterministic_hashable_serializable_and_version_aware() {
    let product = id();
    assert_eq!(
        product.to_string(),
        "derived.rs1m/US.AAPL:US.QQQ/date=2026-08-03/interval=1m/session=regular/calc=rs1m-v1/schema=1"
    );
    let serialized = serde_json::to_string(&product).unwrap();
    assert_eq!(
        serde_json::from_str::<ProductId>(&serialized).unwrap(),
        product
    );
    assert!(ProductId::new(
        "derived",
        ProductKind::Rs1m,
        ProductLayer::Derived,
        None,
        "",
        None,
        None,
        BTreeMap::new(),
        1,
        None
    )
    .is_err());
}

#[test]
fn resource_revision_has_explicit_noop_newer_stale_epoch_and_incompatible_semantics() {
    let base = ResourceRevision::new(7, 2, 3, 4, Some(10), 1, Some("v1".into()));
    assert_eq!(base.compare(&base), RevisionComparison::NoOp);
    assert_eq!(
        ResourceRevision::new(7, 2, 3, 5, Some(11), 1, Some("v1".into())).compare(&base),
        RevisionComparison::Newer
    );
    assert_eq!(
        ResourceRevision::new(7, 2, 3, 3, Some(9), 1, Some("v1".into())).compare(&base),
        RevisionComparison::Older
    );
    assert_eq!(
        ResourceRevision::new(8, 2, 3, 4, Some(10), 1, Some("v1".into())).compare(&base),
        RevisionComparison::DifferentEpoch
    );
    assert_eq!(
        ResourceRevision::new(7, 2, 3, 4, Some(10), 2, Some("v1".into())).compare(&base),
        RevisionComparison::Incompatible
    );
}

#[test]
fn product_state_is_serializable_and_not_inferred_from_payload() {
    let state = ProductState::Partial {
        reason: "benchmark missing at minute 3".into(),
    };
    assert_eq!(
        serde_json::from_str::<ProductState>(&serde_json::to_string(&state).unwrap()).unwrap(),
        state
    );
}
