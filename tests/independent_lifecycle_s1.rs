//! 000S.1 — independent daemon/TUI lifecycle command contracts.

use std::fs;

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn tui_does_not_spawn_or_stop_daemon_in_normal_path() {
    let tui = fs::read_to_string(root().join("scripts/start-tui.sh")).unwrap();
    assert!(tui.contains("cannot reach moo-daemon"));
    assert!(tui.contains("scripts/start-daemon.sh"));
    assert!(!tui.contains("moo-daemon >"));
    assert!(!tui.contains("kill -TERM"));
}

#[test]
fn daemon_scripts_separate_start_readiness_and_explicit_stop_ownership() {
    let start = fs::read_to_string(root().join("scripts/start-daemon.sh")).unwrap();
    let stop = fs::read_to_string(root().join("scripts/stop-daemon.sh")).unwrap();
    assert!(start.contains("exec cargo run --bin moo-daemon"));
    assert!(start.contains("--background"));
    assert!(start.contains("--probe"));
    assert!(stop.contains("kill -TERM"));
    assert!(stop.contains("PID file"));
}
