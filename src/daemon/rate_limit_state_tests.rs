/// Deterministic tests for the rate-limit state machine.
///
/// These tests use `start_paused = true` (fake clock) so there are no real
/// sleeps.  All timing is driven by manual `Instant` values, covering all
/// required table-driven cases from the Phase 468A2 spec.
///
/// Required cases:
///   before eligible -> local RateLimited, zero remote calls
///   exactly at eligible -> one remote call
///   after eligible -> one remote call
///   two concurrent callers at eligible -> one remote call
///   successful retry -> state cleared and cache populated
///   retry rate-limited again -> next eligible time advanced
///   local calls during 31s quiet window -> zero remote calls
use std::time::{Duration, Instant};

use super::{RateLimitState, RETRY_ELIGIBILITY_WINDOW};

// ---------------------------------------------------------------------------
// Helper: create a state that has recorded a rate-limit at `t0`
// ---------------------------------------------------------------------------
fn rate_limited_state(t0: Instant) -> RateLimitState {
    let mut state = RateLimitState::default();
    state.record_rate_limit("test_group", t0);
    state
}

// ---------------------------------------------------------------------------
// before eligible -> local RateLimited, zero remote calls
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn before_eligible_is_rate_limited() {
    let t0 = Instant::now();
    let state = rate_limited_state(t0);

    // Immediately after rate-limit, before eligibility window.
    assert!(state.is_rate_limited("test_group", t0));

    // Just before eligibility
    let just_before = t0 + RETRY_ELIGIBILITY_WINDOW - Duration::from_nanos(1);
    assert!(state.is_rate_limited("test_group", just_before));

    // try_acquire_flight should fail
    let mut state = rate_limited_state(t0);
    assert!(!state.try_acquire_flight("test_group", t0));
    assert!(!state.try_acquire_flight("test_group", just_before));
}

// ---------------------------------------------------------------------------
// exactly at eligible -> one remote call
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn at_eligible_allows_one_remote_call() {
    let t0 = Instant::now();
    let eligible = t0 + RETRY_ELIGIBILITY_WINDOW;

    let mut state = rate_limited_state(t0);
    assert!(!state.is_rate_limited("test_group", eligible));
    assert!(state.try_acquire_flight("test_group", eligible));
    assert!(state.is_in_flight("test_group"));
}

// ---------------------------------------------------------------------------
// after eligible -> one remote call
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn after_eligible_allows_one_remote_call() {
    let t0 = Instant::now();
    let after = t0 + RETRY_ELIGIBILITY_WINDOW + Duration::from_secs(10);

    let mut state = rate_limited_state(t0);
    assert!(!state.is_rate_limited("test_group", after));
    assert!(state.try_acquire_flight("test_group", after));
    assert!(state.is_in_flight("test_group"));
}

// ---------------------------------------------------------------------------
// two concurrent callers at eligible -> one remote call (single-flight)
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn two_concurrent_callers_single_flight() {
    let t0 = Instant::now();
    let eligible = t0 + RETRY_ELIGIBILITY_WINDOW;

    let mut state = rate_limited_state(t0);

    // First caller acquires flight.
    assert!(state.try_acquire_flight("test_group", eligible));
    assert!(state.is_in_flight("test_group"));

    // Second concurrent caller is denied.
    assert!(!state.try_acquire_flight("test_group", eligible));

    // First caller completes (successful retry).
    state.complete_request("test_group", eligible, false);

    // State should be cleared entirely.
    assert!(!state.is_rate_limited("test_group", eligible));
    assert!(!state.is_in_flight("test_group"));
}

// ---------------------------------------------------------------------------
// successful retry -> state cleared and cache populated
//   (cache population is checked in service-level tests; here we verify
//    that complete_request(success) clears the state)
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn successful_retry_clears_state() {
    let t0 = Instant::now();
    let eligible = t0 + RETRY_ELIGIBILITY_WINDOW;

    let mut state = rate_limited_state(t0);
    assert!(state.is_rate_limited("test_group", t0));

    state.complete_request("test_group", eligible, false);

    assert!(!state.is_rate_limited("test_group", eligible));
    assert!(!state.is_in_flight("test_group"));
    assert!(state.retry_eligible_at("test_group").is_none());
}

// ---------------------------------------------------------------------------
// retry rate-limited again -> next eligible time advanced
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn retry_rate_limited_again_extends_window() {
    let t0 = Instant::now();
    let eligible = t0 + RETRY_ELIGIBILITY_WINDOW;

    let mut state = rate_limited_state(t0);

    // First retry gets rate-limited again.
    state.complete_request("test_group", eligible, true);

    // Should now be rate-limited again.
    assert!(state.is_rate_limited("test_group", eligible));

    // Next eligibility should be from the new rate-limit time.
    let new_eligible = eligible + RETRY_ELIGIBILITY_WINDOW;
    assert!(!state.is_rate_limited("test_group", new_eligible));
}

// ---------------------------------------------------------------------------
// local calls during 31s quiet window -> zero remote calls
// (try_acquire_flight returns false, and is_rate_limited returns true)
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn quiet_window_blocks_local_calls() {
    let t0 = Instant::now();
    let state = rate_limited_state(t0);

    // Sample many points during the quiet window.
    let intervals = [
        Duration::ZERO,
        Duration::from_secs(1),
        Duration::from_secs(5),
        Duration::from_secs(15),
        Duration::from_secs(30),
        Duration::from_secs(30) + Duration::from_millis(999),
    ];

    for offset in intervals {
        let now = t0 + offset;
        assert!(
            state.is_rate_limited("test_group", now),
            "expected rate-limited at offset {offset:?}"
        );
    }

    // Also verify try_acquire_flight consistently denies.
    for offset in intervals {
        let now = t0 + offset;
        let mut s = rate_limited_state(t0);
        assert!(
            !s.try_acquire_flight("test_group", now),
            "expected deny at offset {offset:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Multiple groups do not interfere
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn multiple_groups_independent() {
    let t0 = Instant::now();
    let mut state = RateLimitState::default();

    state.record_rate_limit("group_a", t0);
    state.record_rate_limit("group_b", t0);

    // Both rate-limited.
    assert!(state.is_rate_limited("group_a", t0));
    assert!(state.is_rate_limited("group_b", t0));

    let eligible = t0 + RETRY_ELIGIBILITY_WINDOW;

    // group_a retries successfully.
    assert!(state.try_acquire_flight("group_a", eligible));
    state.complete_request("group_a", eligible, false);

    // group_a should be cleared.
    assert!(!state.is_rate_limited("group_a", eligible));

    // group_b is still tracked and has its own eligibility.
    assert!(state.retry_eligible_at("group_b").is_some());

    // group_b can retry at its eligibility time (same as group_a's since
    // both were recorded at t0).
    assert!(state.try_acquire_flight("group_b", eligible));
    state.complete_request("group_b", eligible, false);
    assert!(!state.is_rate_limited("group_b", eligible));

    // group_b should now be cleared entirely.
    assert!(state.retry_eligible_at("group_b").is_none());
}

// ---------------------------------------------------------------------------
// Unknown (unregistered) group: not rate-limited, flight always acquired
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn unknown_group_not_rate_limited() {
    let mut state = RateLimitState::default();
    let now = Instant::now();

    assert!(!state.is_rate_limited("unknown", now));
    assert!(state.try_acquire_flight("unknown", now));
    state.release_flight("unknown"); // no-op
    assert!(!state.is_in_flight("unknown"));
}

// ---------------------------------------------------------------------------
// Diagnostic status reflects state accurately
// ---------------------------------------------------------------------------
#[tokio::test(start_paused = true)]
async fn diagnostic_status_accuracy() {
    let t0 = Instant::now();
    let mut state = RateLimitState::default();

    state.record_rate_limit("g1", t0);
    state.record_rate_limit("g2", t0);

    let status = state.diagnostic_status();
    assert_eq!(status.len(), 2);
    assert_eq!(status[0].group_name, "g1");
    assert_eq!(status[1].group_name, "g2");
    assert!(!status[0].in_flight);
    assert!(!status[1].in_flight);

    // Acquire one flight.
    let eligible = t0 + RETRY_ELIGIBILITY_WINDOW;
    state.try_acquire_flight("g1", eligible);
    let status = state.diagnostic_status();
    assert!(status.iter().any(|s| s.group_name == "g1" && s.in_flight));
    assert!(status.iter().any(|s| s.group_name == "g2" && !s.in_flight));
}
