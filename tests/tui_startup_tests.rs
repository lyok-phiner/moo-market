use std::{fs, path::PathBuf, time::Duration};

use moo::tui::startup_test_support;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn first_frame_precedes_startup_network_work() {
    let source = fs::read_to_string(root().join("src/tui/app.rs")).unwrap();
    let run = source.find("pub fn run<B: Backend>").unwrap();
    let draw = source[run..].find("terminal.draw(").unwrap();
    let load = source[run..].find("self.load_initial();").unwrap();
    assert!(
        draw < load,
        "first frame must be drawn before startup IPC begins"
    );
}

#[test]
fn startup_network_work_is_owned_by_background_worker() {
    let source = fs::read_to_string(root().join("src/tui/startup.rs")).unwrap();
    assert!(source.contains("thread::spawn"));
    assert!(source.contains("load_watchlist_membership"));
    assert!(source.contains("StartupEvent::Membership"));
    assert!(!source.contains("thread::sleep"));
}

#[test]
fn manual_reload_uses_same_single_startup_worker_path() {
    let source = fs::read_to_string(root().join("src/tui/app_actions.rs")).unwrap();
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
    let source = fs::read_to_string(root().join("src/tui/startup.rs")).unwrap();
    assert!(source.contains("Instant"));
    assert!(source.contains("MOO_STARTUP_TIMING"));
    assert!(!source.contains("SystemTime"));
}

#[test]
fn event_loop_drains_startup_without_waiting_on_worker() {
    let source = fs::read_to_string(root().join("src/tui/app.rs")).unwrap();
    assert!(source.contains("self.drain_startup_events();"));
    assert!(source.contains("try_recv()"));
    assert!(!source.contains("startup_worker.join"));
}
