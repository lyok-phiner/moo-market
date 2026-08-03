use std::{fs, path::PathBuf, time::Duration};

use moo_tui_core::tui::startup_test_support;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn first_frame_precedes_startup_network_work() {
    let source = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/app.rs")).unwrap();
    // Structural contract: inside `run<W: …>` the very first `terminal.draw(`
    // (first frame) must precede `self.load_initial();` (startup IPC).
    let run = source
        .find("pub fn run<W")
        .unwrap_or_else(|| source.find("pub fn run(").expect("run entry point exists"));
    let draw = source[run..]
        .find("terminal.draw(")
        .expect("first frame draw");
    let load = source[run..]
        .find("self.load_initial();")
        .expect("startup load call");
    assert!(
        draw < load,
        "first frame must be drawn before startup IPC begins"
    );
}

#[test]
fn startup_network_work_is_owned_by_background_worker() {
    let source = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/startup.rs")).unwrap();
    assert!(source.contains("thread::spawn"));
    assert!(source.contains("load_watchlist_membership"));
    assert!(source.contains("StartupEvent::Membership"));
    assert!(!source.contains("thread::sleep"));
}

#[test]
fn manual_reload_uses_same_single_startup_worker_path() {
    let source =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/app_actions.rs")).unwrap();
    assert!(source.contains("Action::Reload"));
    assert!(source.contains("self.load_initial();"));
    assert!(!source.contains("self.reload();"));
}

#[test]
fn startup_retry_backoff_is_bounded_and_exponential() {
    assert_eq!(
        startup_test_support::retry_delay(1),
        Duration::from_millis(250)
    );
    assert_eq!(
        startup_test_support::retry_delay(2),
        Duration::from_millis(500)
    );
    assert_eq!(startup_test_support::retry_delay(3), Duration::from_secs(1));
    assert_eq!(
        startup_test_support::retry_delay(20),
        Duration::from_secs(8)
    );
}

#[test]
fn startup_timing_uses_monotonic_clock_and_is_opt_in() {
    let source = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/startup.rs")).unwrap();
    assert!(source.contains("Instant"));
    assert!(source.contains("MOO_STARTUP_TIMING"));
    assert!(!source.contains("SystemTime"));
}

#[test]
fn event_loop_drains_startup_without_waiting_on_worker() {
    let source = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/app.rs")).unwrap();
    // Structural contract: the event loop drains startup events through the
    // non-blocking `drain_startup_events()` call (used as an if-condition) and
    // never joins/waits on the startup worker thread.
    assert!(
        source.contains("drain_startup_events()"),
        "event loop must drain startup events"
    );
    assert!(
        source.contains("try_recv()"),
        "drain must be non-blocking (try_recv)"
    );
    assert!(
        !source.contains("startup_worker.join"),
        "event loop must not block on the startup worker"
    );
}
