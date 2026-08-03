use super::*;
use std::time::{Duration, Instant};

fn fast_durations() -> UiStatusDurations {
    UiStatusDurations {
        info: Duration::from_millis(500),
        success: Duration::from_millis(1000),
        warning: Duration::from_millis(2000),
        error: Duration::from_millis(2000),
    }
}

fn arb() -> StatusArbitrator {
    StatusArbitrator::new(fast_durations())
}

// ── priority tests ───────────────────────────────────────────────────

#[test]
fn priority_invariants_hold() {
    let mut a = arb();
    let now = Instant::now();

    // System Error > Watchlist Warning
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "w".into(),
        now,
    );
    assert!(a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::System,
        "e".into(),
        now
    ));

    // LiveIpc Error > Watchlist Success
    let mut a = arb();
    a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "s".into(),
        now,
    );
    assert!(a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "e".into(),
        now
    ));

    // Watchlist Warning > System Success
    let mut a = arb();
    a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::System,
        "s".into(),
        now,
    );
    assert!(a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "w".into(),
        now
    ));

    // Watchlist Success > LiveIpc Info
    let mut a = arb();
    a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::LiveIpc,
        "i".into(),
        now,
    );
    assert!(a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "s".into(),
        now
    ));

    // Watchlist Info > LiveIpc Info
    let mut a = arb();
    a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::LiveIpc,
        "i1".into(),
        now,
    );
    assert!(a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::WatchlistMutation,
        "i2".into(),
        now
    ));
}

#[test]
fn all_error_priorities_exceed_all_warning_priorities() {
    assert_all_sources_outrank(UiMessageSeverity::Error, UiMessageSeverity::Warning);
}

#[test]
fn all_warning_priorities_exceed_all_success_priorities() {
    assert_all_sources_outrank(UiMessageSeverity::Warning, UiMessageSeverity::Success);
}

#[test]
fn all_success_priorities_exceed_all_info_priorities() {
    assert_all_sources_outrank(UiMessageSeverity::Success, UiMessageSeverity::Info);
}

fn assert_all_sources_outrank(higher: UiMessageSeverity, lower: UiMessageSeverity) {
    let sources = [
        UiMessageSource::WatchlistMutation,
        UiMessageSource::System,
        UiMessageSource::LiveIpc,
    ];
    for higher_source in sources {
        for lower_source in sources {
            assert!(
                message_priority(higher_source, higher) > message_priority(lower_source, lower),
                "{higher_source:?} {higher:?} must outrank {lower_source:?} {lower:?}"
            );
        }
    }
}

#[test]
fn source_modifier_never_crosses_severity_boundary() {
    let severities = [
        UiMessageSeverity::Error,
        UiMessageSeverity::Warning,
        UiMessageSeverity::Success,
        UiMessageSeverity::Info,
    ];
    let sources = [
        UiMessageSource::WatchlistMutation,
        UiMessageSource::System,
        UiMessageSource::LiveIpc,
    ];
    for severity in severities {
        let priorities = sources.map(|source| message_priority(source, severity));
        let spread = priorities.iter().max().unwrap() - priorities.iter().min().unwrap();
        assert!(spread < 100, "source spread crossed a severity boundary");
    }
}

#[test]
fn higher_severity_replaces_lower_severity() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "w".into(),
        now,
    );
    assert!(a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "e".into(),
        now
    ));
}

#[test]
fn lower_severity_does_not_replace_higher_severity() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::System,
        "e".into(),
        now,
    );
    assert!(!a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "w".into(),
        now
    ));
}

#[test]
fn same_priority_newer_message_replaces_older() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "w1".into(),
        now,
    );
    assert!(a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "w2".into(),
        now + Duration::from_millis(10)
    ));
}

// ── expiration tests ─────────────────────────────────────────────────

#[test]
fn watchlist_success_remains_visible_until_expiry() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "Added X to G".into(),
        now,
    );
    // Still visible at 500ms (within 1000ms success duration)
    assert!(a.active_text(now + Duration::from_millis(500)).is_some());
    // Expired at 1001ms
    assert!(a.active_text(now + Duration::from_millis(1001)).is_none());
}

#[test]
fn watchlist_warning_remains_visible_until_expiry() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "timeout".into(),
        now,
    );
    // Still visible at 1500ms (within 2000ms warning duration)
    assert!(a.active_text(now + Duration::from_millis(1500)).is_some());
    // Expired at 2001ms
    assert!(a.active_text(now + Duration::from_millis(2001)).is_none());
}

#[test]
fn expired_warning_allows_lower_priority_message() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "timeout".into(),
        now,
    );
    let replaced = a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::LiveIpc,
        "connected".into(),
        now + Duration::from_millis(2001),
    );
    assert!(replaced);
    assert_eq!(
        a.active_text(now + Duration::from_millis(2001)).unwrap(),
        "connected"
    );
}

#[test]
fn new_user_action_replaces_expired_message() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "Added X".into(),
        now,
    );
    let replaced = a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "Added Y".into(),
        now + Duration::from_millis(1500),
    );
    assert!(replaced);
    assert_eq!(
        a.active_text(now + Duration::from_millis(1500)).unwrap(),
        "Added Y"
    );
}

// ── deduplication tests ──────────────────────────────────────────────

#[test]
fn live_ipc_duplicate_is_suppressed_before_priority_evaluation() {
    let mut a = arb();
    let now = Instant::now();
    assert!(a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "connection refused".into(),
        now,
    ));
    assert!(a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::WatchlistMutation,
        "protocol error".into(),
        now + Duration::from_millis(10),
    ));
    assert!(!a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "connection refused".into(),
        now + Duration::from_millis(20),
    ));
    assert_eq!(
        a.active_text(now + Duration::from_millis(20)),
        Some("protocol error")
    );
}

#[test]
fn repeated_live_disconnect_message_is_deduplicated() {
    let mut a = arb();
    let now = Instant::now();
    let published1 = a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "connection refused".into(),
        now,
    );
    assert!(published1);
    let published2 = a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "connection refused".into(),
        now + Duration::from_millis(100),
    );
    assert!(
        !published2,
        "identical live IPC message should be deduplicated"
    );
}

#[test]
fn live_ipc_state_message_is_emitted_only_on_transition() {
    let mut a = arb();
    let now = Instant::now();
    // First disconnect
    assert!(a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "disconnected".into(),
        now,
    ));
    // Same disconnect — suppressed
    assert!(!a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "disconnected".into(),
        now + Duration::from_millis(100),
    ));
    // Transition to connected
    assert!(a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::LiveIpc,
        "connected".into(),
        now + Duration::from_millis(2500),
    ));
}

#[test]
fn deduplication_does_not_suppress_new_watchlist_message() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "disconnected".into(),
        now,
    );
    // Watchlist Error (430) > LiveIpc Error (410), should replace it
    let published = a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::WatchlistMutation,
        "protocol error".into(),
        now + Duration::from_millis(50),
    );
    assert!(published);
    assert_eq!(
        a.active_text(now + Duration::from_millis(50)).unwrap(),
        "protocol error"
    );
}

// ── offline mutation tests ───────────────────────────────────────────

#[test]
fn offline_watchlist_connection_lost_remains_visible_despite_live_ipc_loop() {
    let mut a = arb();
    let now = Instant::now();

    // Initial LiveIpc error sets the dedup text.
    a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "connection refused".into(),
        now,
    );

    // Jump forward in time so the LiveIpc error expires (e.g. 8 seconds)
    let later = now + Duration::from_secs(9);

    // Watchlist ConnectionLost warning published after expiry
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "request status unknown after connection loss".into(),
        later,
    );

    // Live IPC fires 10 identical disconnected messages at 100ms intervals
    for i in 1..=10 {
        let t = later + Duration::from_millis(i * 100);
        a.publish(
            UiMessageSeverity::Error,
            UiMessageSource::LiveIpc,
            "connection refused".into(),
            t,
        );
        // The LiveIpc errors are suppressed by dedup, so the warning survives
        assert_eq!(
            a.active_text(t).unwrap(),
            "request status unknown after connection loss",
            "watchlist warning should survive at tick {i}"
        );
    }
}

#[test]
fn offline_watchlist_warning_is_not_reclassified_as_generic_live_error() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "unknown state".into(),
        now,
    );
    let active = a.active_status(now).unwrap();
    assert_eq!(active.source, UiMessageSource::WatchlistMutation);
    assert_eq!(active.severity, UiMessageSeverity::Warning);
}

// ── reconnect tests ─────────────────────────────────────────────────

#[test]
fn reconnect_info_does_not_override_active_watchlist_warning() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "unknown state".into(),
        now,
    );
    // Reconnect info after 500ms
    let replaced = a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::LiveIpc,
        "reconnected".into(),
        now + Duration::from_millis(500),
    );
    assert!(!replaced);
    assert_eq!(
        a.active_text(now + Duration::from_millis(500)).unwrap(),
        "unknown state"
    );
}

#[test]
fn new_watchlist_action_can_replace_old_warning() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "old warning".into(),
        now,
    );
    // New user watchlist action (same priority)
    let replaced = a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "Added X to G".into(),
        now + Duration::from_millis(100),
    );
    // Same source, but Success (pri 60) < Warning (pri 70) — so should NOT replace
    // unless Warning has expired. Let's test after expiry:
    assert!(!replaced);
    // After warning expires
    let replaced2 = a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "Added X to G".into(),
        now + Duration::from_millis(2001),
    );
    assert!(replaced2);
}

#[test]
fn new_watchlist_warning_replaces_old_warning() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "old warning".into(),
        now,
    );
    // Same severity same source — equal priority replaces
    let replaced = a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "new warning".into(),
        now + Duration::from_millis(100),
    );
    assert!(replaced);
    assert_eq!(
        a.active_text(now + Duration::from_millis(100)).unwrap(),
        "new warning"
    );
}

// ── source/severity tests ────────────────────────────────────────────

#[test]
fn watchlist_success_uses_success_severity() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Success,
        UiMessageSource::WatchlistMutation,
        "Added X".into(),
        now,
    );
    assert_eq!(
        a.active_status(now).unwrap().severity,
        UiMessageSeverity::Success
    );
}

#[test]
fn watchlist_timeout_uses_warning_severity() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "timeout".into(),
        now,
    );
    assert_eq!(
        a.active_status(now).unwrap().severity,
        UiMessageSeverity::Warning
    );
}

#[test]
fn watchlist_connection_lost_uses_warning_severity() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Warning,
        UiMessageSource::WatchlistMutation,
        "connection lost".into(),
        now,
    );
    assert_eq!(
        a.active_status(now).unwrap().severity,
        UiMessageSeverity::Warning
    );
}

#[test]
fn watchlist_remote_error_uses_error_severity() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::WatchlistMutation,
        "group not found".into(),
        now,
    );
    assert_eq!(
        a.active_status(now).unwrap().severity,
        UiMessageSeverity::Error
    );
}

#[test]
fn live_disconnect_uses_live_ipc_source() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Error,
        UiMessageSource::LiveIpc,
        "disconnected".into(),
        now,
    );
    assert_eq!(
        a.active_status(now).unwrap().source,
        UiMessageSource::LiveIpc
    );
}

// ── clear_expired tests ──────────────────────────────────────────────

#[test]
fn clear_expired_returns_true_when_message_expired() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::LiveIpc,
        "info".into(),
        now,
    );
    assert!(!a.clear_expired(now + Duration::from_millis(100)));
    assert!(a.clear_expired(now + Duration::from_millis(501)));
}

// ── new pending replaces existing pending ────────────────────────────

#[test]
fn watchlist_pending_replaces_previous_pending() {
    let mut a = arb();
    let now = Instant::now();
    a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::WatchlistMutation,
        "Adding X…".into(),
        now,
    );
    let replaced = a.publish(
        UiMessageSeverity::Info,
        UiMessageSource::WatchlistMutation,
        "Removing Y…".into(),
        now + Duration::from_millis(50),
    );
    assert!(replaced);
    assert_eq!(
        a.active_text(now + Duration::from_millis(50)).unwrap(),
        "Removing Y…"
    );
}
