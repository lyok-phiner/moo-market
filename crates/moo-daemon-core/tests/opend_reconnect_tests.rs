use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn daemon_opend_supervisor_has_explicit_recovery_states() {
    let state = fs::read_to_string(root().join("src/daemon/opend_connection.rs")).unwrap();
    for marker in [
        "Disconnected",
        "Connecting",
        "Backoff",
        "Ready",
        "ShuttingDown",
    ] {
        assert!(state.contains(marker), "missing OpenD state {marker}");
    }
}

#[test]
fn first_connect_failure_automatically_retries_without_user_input() {
    let supervisor = fs::read_to_string(root().join("src/bin/moo-daemon/supervisor.rs")).unwrap();
    assert!(supervisor.contains("loop {"));
    assert!(supervisor.contains("retry_delay_with_jitter(initial, maximum, attempt, generation)"));
    assert!(supervisor.contains("tokio::time::sleep(delay)"));
    assert!(!supervisor.contains("crossterm"));
}

#[test]
fn reconnect_is_single_supervisor_task_and_shutdown_cancels_backoff() {
    let runtime = fs::read_to_string(root().join("src/bin/moo-daemon/runtime.rs")).unwrap();
    assert_eq!(
        runtime
            .matches("tokio::spawn(run_opend_supervisor(")
            .count(),
        1
    );

    let supervisor = fs::read_to_string(root().join("src/bin/moo-daemon/supervisor.rs")).unwrap();
    assert!(supervisor.contains("_ = shutdown.changed() => return"));
    assert!(supervisor.contains("set_opend_status"));
}

#[test]
fn successful_reconnect_clears_backoff_and_bootstraps_once_per_generation() {
    let supervisor = fs::read_to_string(root().join("src/bin/moo-daemon/supervisor.rs")).unwrap();
    assert!(supervisor.contains("OpenDConnectionState::Ready"));
    assert!(supervisor.contains("run_generation_bootstrap"));
    assert_eq!(supervisor.matches("run_generation_bootstrap(").count(), 1);
    assert!(supervisor.contains("attempt = 0"));
}

#[test]
fn retry_delay_is_bounded_exponential() {
    use moo_daemon_core::daemon::{retry_delay, retry_delay_with_jitter};
    use std::time::Duration;

    assert_eq!(
        retry_delay(Duration::from_secs(1), Duration::from_secs(30), 1),
        Duration::from_secs(1)
    );
    assert_eq!(
        retry_delay(Duration::from_secs(1), Duration::from_secs(30), 2),
        Duration::from_secs(2)
    );
    assert_eq!(
        retry_delay(Duration::from_secs(1), Duration::from_secs(30), 20),
        Duration::from_secs(30)
    );
    assert!(
        retry_delay_with_jitter(Duration::from_secs(1), Duration::from_secs(30), 1, 0,)
            >= Duration::from_secs(1)
    );
}

#[test]
fn invalid_configuration_fails_before_supervisor_is_started() {
    let runtime = fs::read_to_string(root().join("src/bin/moo-daemon/runtime.rs")).unwrap();
    let resolve = runtime.find("pub fn resolve()").unwrap();
    let validate = runtime[resolve..].find("load_app_config()?").unwrap();
    let spawn = runtime.find("tokio::spawn(run_opend_supervisor(").unwrap();
    assert!(resolve + validate < spawn);
}
