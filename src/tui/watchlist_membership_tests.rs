use super::*;
use crate::Market;

fn security(code: &str) -> Security {
    Security {
        market: Market::Us,
        code: code.into(),
        security_type: crate::SecurityType::Unknown,
    }
}
fn group() -> WatchlistGroupName {
    WatchlistGroupName::new("RustTest").unwrap()
}

#[test]
fn ready_member_shows_marker_and_non_member_does_not() {
    let snapshot = build_snapshot(1, group(), vec![security("NOW")], Instant::now(), 1, 1).unwrap();
    let state = WatchlistMembershipState::Ready(snapshot);
    assert_eq!(state.view(&security("NOW")), MembershipView::Member);
    assert_eq!(state.view(&security("GTLB")), MembershipView::NotMember);
}

#[test]
fn non_ready_states_hide_markers() {
    let now = Instant::now();
    let snapshot = build_snapshot(1, group(), vec![security("NOW")], now, 1, 1).unwrap();
    let states = [
        WatchlistMembershipState::Unconfigured,
        WatchlistMembershipState::Loading {
            last_snapshot: Some(snapshot.clone()),
        },
        WatchlistMembershipState::Stale(snapshot.clone()),
        WatchlistMembershipState::Error {
            last_snapshot: Some(snapshot),
            message: "x".into(),
        },
    ];
    for state in states {
        assert_eq!(state.view(&security("NOW")), MembershipView::Unknown);
    }
}

#[test]
fn ttl_expiry_marks_ready_snapshot_stale() {
    let now = Instant::now();
    let snapshot = build_snapshot(1, group(), vec![security("NOW")], now, 1, 1).unwrap();
    let mut state = WatchlistMembershipState::Ready(snapshot);
    assert!(!state.expire_at(now + Duration::from_secs(29), Duration::from_secs(30)));
    assert!(state.expire_at(now + Duration::from_secs(30), Duration::from_secs(30)));
    assert!(matches!(state, WatchlistMembershipState::Stale(_)));
}

#[test]
fn duplicate_symbols_fail_closed() {
    let result = build_snapshot(
        1,
        group(),
        vec![security("NOW"), security("NOW")],
        Instant::now(),
        1,
        1,
    );
    assert!(result.is_err());
}

#[test]
fn confirmed_order_replaces_snapshot_without_inferring_add_position() {
    let now = Instant::now();
    let snapshot = build_snapshot(1, group(), vec![security("NOW")], now, 1, 1).unwrap();
    let mut state = WatchlistMembershipState::Ready(snapshot);
    let confirmed = vec![security("NOW"), security("GTLB")];
    let applied = state
        .apply_confirmed_order(1, group(), confirmed.clone(), now, 2, 1)
        .unwrap();
    assert_eq!(applied.ordered_symbols, confirmed);
    assert!(matches!(state, WatchlistMembershipState::Ready(_)));
    assert_eq!(state.view(&security("GTLB")), MembershipView::Member);
}

#[test]
fn invalid_confirmed_order_retains_previous_snapshot() {
    let snapshot = build_snapshot(1, group(), vec![security("NOW")], Instant::now(), 1, 1).unwrap();
    let mut state = WatchlistMembershipState::Ready(snapshot);
    let result = state.apply_confirmed_order(
        1,
        group(),
        vec![security("GTLB"), security("GTLB")],
        Instant::now(),
        2,
        1,
    );
    assert!(result.is_err());
    assert!(
        matches!(&state, WatchlistMembershipState::Ready(s) if s.ordered_symbols == vec![security("NOW")])
    );
}

#[test]
fn mutation_group_resolution_distinguishes_state() {
    let snapshot = build_snapshot(1, group(), vec![security("NOW")], Instant::now(), 1, 1).unwrap();
    assert_eq!(
        WatchlistMembershipState::Ready(snapshot.clone())
            .mutation_group()
            .unwrap(),
        &group()
    );
    assert_eq!(
        WatchlistMembershipState::Loading {
            last_snapshot: None
        }
        .mutation_group()
        .unwrap_err(),
        WatchlistMutationPreconditionError::Loading
    );
    assert_eq!(
        WatchlistMembershipState::Unconfigured
            .mutation_group()
            .unwrap_err(),
        WatchlistMutationPreconditionError::Unconfigured
    );
    assert_eq!(
        WatchlistMembershipState::Error {
            last_snapshot: None,
            message: "offline".into(),
        }
        .mutation_group()
        .unwrap_err(),
        WatchlistMutationPreconditionError::RefreshFailed
    );
    assert_eq!(
        WatchlistMembershipState::Error {
            last_snapshot: Some(snapshot),
            message: "offline".into(),
        }
        .mutation_group()
        .unwrap_err(),
        WatchlistMutationPreconditionError::RefreshFailed
    );
}

#[test]
fn loading_with_last_snapshot_never_allows_stale_mutation_group() {
    let snapshot = build_snapshot(1, group(), vec![security("NOW")], Instant::now(), 1, 1).unwrap();
    assert_eq!(
        WatchlistMembershipState::Loading {
            last_snapshot: Some(snapshot)
        }
        .mutation_group()
        .unwrap_err(),
        WatchlistMutationPreconditionError::Loading
    );
}

#[test]
fn thousand_symbol_lookup_is_constant_set_lookup() {
    let symbols = (0..1000).map(|i| security(&format!("S{i}"))).collect();
    let snapshot = build_snapshot(1, group(), symbols, Instant::now(), 1, 1).unwrap();
    let state = WatchlistMembershipState::Ready(snapshot);
    for i in 0..1000 {
        assert_eq!(
            state.view(&security(&format!("S{i}"))),
            MembershipView::Member
        );
    }
}
