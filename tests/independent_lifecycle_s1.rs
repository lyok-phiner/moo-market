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
fn daemon_scripts_delegate_to_the_daemon_cli() {
    // 000S.10: scripts are thin wrappers; the daemon binary owns the lifecycle.
    let start = fs::read_to_string(root().join("scripts/start-daemon.sh")).unwrap();
    let stop = fs::read_to_string(root().join("scripts/stop-daemon.sh")).unwrap();
    assert!(
        start.contains("moo-daemon") && start.contains("start"),
        "start script must delegate"
    );
    assert!(
        !start.contains("kill -TERM"),
        "no shell-owned shutdown in scripts"
    );
    assert!(
        !start.contains("nohup"),
        "no shell backgrounding in scripts"
    );
    assert!(
        stop.contains("moo-daemon") && stop.contains("stop"),
        "stop script must delegate"
    );
    assert!(
        !stop.contains("kill -TERM"),
        "no duplicate PID logic in scripts"
    );
}
