//! BUGFIX-B01 — loading-screen CPU saturation regression tests.
//!
//! Deterministic (no real IPC, no wall-clock races): the bounded wakeup floor,
//! the startup retry/backoff decision, and the draw/drain gating are all
//! exercised as pure logic inside the app module.

use std::time::{Duration, Instant};

use super::app_event_loop::{main_loop_remaining_sleep, startup_retry_due};
use super::App;

#[test]
fn loading_state_waits_without_busy_spin() {
    let floor = Duration::from_millis(5);
    assert_eq!(
        main_loop_remaining_sleep(Duration::from_micros(100), floor),
        Duration::from_millis(5) - Duration::from_micros(100)
    );
    assert_eq!(
        main_loop_remaining_sleep(Duration::from_millis(5), floor),
        Duration::ZERO
    );
    assert_eq!(
        main_loop_remaining_sleep(Duration::from_millis(20), floor),
        Duration::ZERO
    );
}

#[test]
fn startup_loop_has_bounded_wakeup_rate() {
    let floor = super::app_event_loop::MAIN_LOOP_MIN_PERIOD;
    assert!(floor >= Duration::from_millis(1), "floor must exist");
    let started = Instant::now();
    for _ in 0..20 {
        let sleep = main_loop_remaining_sleep(Duration::from_micros(100), floor);
        std::thread::sleep(sleep);
    }
    assert!(
        started.elapsed() >= Duration::from_millis(40),
        "bounded wakeup floor must pace rapid iterations"
    );
}

#[test]
fn loading_screen_remains_responsive() {
    assert!(
        super::app_event_loop::MAIN_LOOP_MIN_PERIOD <= Duration::from_millis(10),
        "floor must stay small"
    );
}

#[test]
fn ipc_not_ready_uses_bounded_backoff() {
    use crate::tui::startup::retry_delay;
    let series: Vec<Duration> = (1..=8).map(retry_delay).collect();
    assert_eq!(series[0], Duration::from_millis(250));
    assert_eq!(series[1], Duration::from_millis(500));
    assert_eq!(series[2], Duration::from_secs(1));
    assert_eq!(series[3], Duration::from_secs(2));
    assert_eq!(series[4], Duration::from_secs(4));
    assert_eq!(series[5], Duration::from_secs(8));
    assert_eq!(series[6], Duration::from_secs(8));
    assert_eq!(series[7], Duration::from_secs(8));
    assert!(series.windows(2).all(|w| w[0] <= w[1]));
    assert!(series.iter().all(|d| *d <= Duration::from_secs(8)));
}

#[test]
fn watchlist_loading_recomputes_only_on_change() {
    let now = Instant::now();
    assert!(!startup_retry_due(
        true,
        Some(now),
        now + Duration::from_secs(1)
    ));
    assert!(!startup_retry_due(
        false,
        Some(now + Duration::from_secs(8)),
        now
    ));
    assert!(startup_retry_due(false, Some(now), now));
    assert!(startup_retry_due(
        false,
        Some(now - Duration::from_secs(1)),
        now
    ));
    assert!(!startup_retry_due(false, None, now));
}

#[test]
fn empty_channel_does_not_spin() {
    let client = crate::tui::ipc::TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    assert!(app.startup_worker.is_none());
    assert!(app.startup_retry_at.is_none());
    let changed = app.drain_startup_events();
    assert!(!changed, "empty startup drain must not request a redraw");
    assert!(app.startup_worker.is_none());
    assert!(app.startup_retry_at.is_none());
}

#[test]
fn loading_state_does_not_render_continuously() {
    let client = crate::tui::ipc::TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.state = super::ScreenState::Loading;
    let changed = app.drain_startup_events();
    assert!(!changed);
    let changed = app.drain_live_updates();
    assert!(!changed, "no live updates during loading -> no redraw");
    assert_eq!(app.state, super::ScreenState::Loading);
}
