#[path = "../../support/mod.rs"]
mod support;

use moo::{Market, Security, TimelineAggregate, TimelinePointView, TimelineStatus};
use support::timeline_equivalence::{compare_ipc_snapshot, snapshot_aggregate};

fn point(time: &str, price: &str, volume: i64) -> TimelinePointView {
    TimelinePointView {
        time: time.into(),
        price: price.into(),
        volume: Some(volume),
        avg_price: None,
        previous_close: None,
    }
}

fn session() -> moo::timeline_normalization::TimelineSessionSpec {
    moo::timeline_normalization::TimelineSessionSpec::us_rth()
}

#[test]
fn ready_snapshot_and_ipc_projection_are_field_equal() {
    let symbol = Security::new(Market::Us, "AAPL");
    let mut aggregate = TimelineAggregate::new(symbol, 4);
    assert!(aggregate.apply_complete(
        4,
        None,
        vec![
            point("2026-07-28 09:31:00", "101.0", 2),
            point("2026-07-28 09:30:00", "100.0", 1),
        ]
    ));
    let comparable = snapshot_aggregate(&aggregate, &session());
    let ipc = aggregate.snapshot();
    let result = compare_ipc_snapshot(&comparable, &ipc, &session());
    assert!(result.is_strict_equal(), "{result:?}");
    assert_eq!(comparable.status, TimelineStatus::Ready);
    assert_eq!(comparable.points[0].timestamp, "2026-07-28 09:30:00");
}

#[test]
fn ready_empty_snapshot_preserves_status_and_revision() {
    let symbol = Security::new(Market::Us, "AAPL");
    let mut aggregate = TimelineAggregate::new(symbol, 2);
    assert!(aggregate.apply_complete(2, None, vec![]));
    let snapshot = aggregate.snapshot();
    let comparable = snapshot_aggregate(&aggregate, &session());
    assert_eq!(comparable.status, TimelineStatus::ReadyEmpty);
    assert_eq!(snapshot.revision, 1);
    assert!(compare_ipc_snapshot(&comparable, &snapshot, &session()).is_strict_equal());
}

#[test]
fn error_lifecycle_does_not_emit_a_completion_revision() {
    let symbol = Security::new(Market::Us, "AAPL");
    let mut aggregate = TimelineAggregate::new(symbol, 1);
    assert!(!aggregate.apply_complete(1, None, vec![point("2026-07-28 09:30:00", "NaN", 1)]));
    assert_eq!(aggregate.snapshot().status, TimelineStatus::Error);
    assert_eq!(aggregate.revision(), 0);
}

#[test]
fn generation_and_revision_rules_are_preserved() {
    let symbol = Security::new(Market::Us, "AAPL");
    let mut aggregate = TimelineAggregate::new(symbol, 3);
    assert!(!aggregate.apply_complete(2, None, vec![]));
    assert_eq!(aggregate.generation(), 3);
    assert_eq!(aggregate.revision(), 0);
    assert!(aggregate.apply_complete(4, None, vec![point("2026-07-28 09:30:00", "100", 1)]));
    assert_eq!(aggregate.generation(), 4);
    assert_eq!(aggregate.revision(), 1);
    assert!(aggregate.apply_complete(4, None, vec![point("2026-07-28 09:31:00", "101", 2)]));
    assert_eq!(aggregate.revision(), 2);
}
