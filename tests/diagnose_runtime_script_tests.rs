use std::{
    fs,
    os::unix::fs::PermissionsExt,
    os::unix::net::UnixListener,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn script_path() -> PathBuf {
    repo_root().join("scripts/diagnose-runtime.sh")
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "moo-phase281-{name}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_executable(path: &Path, content: &str) {
    fs::write(path, content).expect("write executable");
    let mut perms = fs::metadata(path).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).expect("chmod");
}

fn fake_bins(dir: &Path) -> (PathBuf, PathBuf) {
    let daemon = dir.join("moo-daemon");
    let tui = dir.join("moo-tui");
    write_executable(&daemon, "#!/usr/bin/env bash\nexit 0\n");
    write_executable(
        &tui,
        r#"#!/usr/bin/env bash
set -euo pipefail
echo "probe $* socket=$MOO_IPC_SOCKET_PATH" >> "$MOO_DEV_TEST_TUI_EVENTS"
exit 0
"#,
    );
    (daemon, tui)
}

fn base_command(dir: &Path) -> Command {
    let (daemon, tui) = fake_bins(dir);
    let mut cmd = Command::new(script_path());
    cmd.env("MOO_DEV_DAEMON_BIN", daemon)
        .env("MOO_DEV_TUI_BIN", tui)
        .env("MOO_DEV_DAEMON_LOG", dir.join("daemon.log"))
        .env("MOO_DEV_DAEMON_PID_FILE", dir.join("daemon.pid"))
        .env("MOO_IPC_SOCKET_PATH", dir.join("moo.sock"))
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_TUI_EVENTS", dir.join("tui.events"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1");
    cmd
}

#[test]
fn diagnostics_resolves_repo_from_script_location() {
    let dir = temp_dir("resolve");
    let output = base_command(&dir)
        .current_dir("/")
        .output()
        .expect("run diagnostics");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("== repository =="));
    assert!(stdout.contains(env!("CARGO_MANIFEST_DIR")));
    assert!(stdout.contains("== summary =="));
}

#[test]
fn diagnostics_reports_environment_and_binaries() {
    let dir = temp_dir("env-bins");
    let output = base_command(&dir)
        .env("MOO_LOG_LEVEL", "debug")
        .env("RUST_LOG", "moo=debug")
        .output()
        .expect("run diagnostics");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("MOO_LOG_LEVEL=debug"));
    assert!(stdout.contains("RUST_LOG=moo=debug"));
    assert!(stdout.contains("ok: daemon executable"));
    assert!(stdout.contains("ok: TUI executable"));
}

#[test]
fn diagnostics_reports_missing_required_command() {
    let dir = temp_dir("missing-command");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_MISSING_COMMAND", "cargo")
        .output()
        .expect("run diagnostics");
    assert!(
        output.status.success(),
        "non-strict diagnostics should complete"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("required command 'cargo'"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("issues: 1"));
}

#[test]
fn diagnostics_strict_returns_nonzero_on_issue() {
    let dir = temp_dir("strict");
    let output = base_command(&dir)
        .arg("--strict")
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "0")
        .output()
        .expect("run diagnostics");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("OpenD TCP check failed"));
}

#[test]
fn diagnostics_reports_opend_unreachable_without_starting_processes() {
    let dir = temp_dir("opend");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "0")
        .output()
        .expect("run diagnostics");
    assert!(
        output.status.success(),
        "non-strict diagnostics should complete"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("OpenD TCP check failed"));
    assert!(
        !dir.join("daemon.pid").exists(),
        "diagnostics must not create PID files"
    );
}

#[test]
fn diagnostics_warns_on_missing_socket_and_log() {
    let dir = temp_dir("missing-socket-log");
    let output = base_command(&dir).output().expect("run diagnostics");
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("IPC socket path does not exist"));
    assert!(stderr.contains("daemon log does not exist"));
}

#[test]
fn diagnostics_refuses_non_socket_path_without_deleting_it() {
    let dir = temp_dir("non-socket");
    let socket = dir.join("moo.sock");
    fs::write(&socket, "not a socket").expect("write file");
    let output = base_command(&dir).output().expect("run diagnostics");
    assert!(
        output.status.success(),
        "non-strict diagnostics should complete"
    );
    assert!(
        socket.exists(),
        "diagnostics must not delete non-socket path"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("not a Unix socket"));
}

#[test]
fn diagnostics_probes_existing_socket_read_only() {
    let dir = temp_dir("socket-probe");
    let socket = dir.join("moo.sock");
    let _listener = UnixListener::bind(&socket).expect("bind socket");
    let output = base_command(&dir).output().expect("run diagnostics");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("ok: Unix socket exists"));
    assert!(stdout.contains("ok: read-only TUI probe succeeded"));
    let events = fs::read_to_string(dir.join("tui.events")).expect("tui events");
    assert!(
        events.contains("--all"),
        "probe should use read-only list/status path"
    );
}

#[test]
fn diagnostics_reports_stale_pid_file() {
    let dir = temp_dir("stale-pid");
    fs::write(dir.join("daemon.pid"), "999999999\n").expect("write pid");
    let output = base_command(&dir).output().expect("run diagnostics");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("PID file is stale"));
    assert!(
        dir.join("daemon.pid").exists(),
        "diagnostics must not delete stale PID files"
    );
}

#[test]
fn diagnostics_reports_non_numeric_pid_file() {
    let dir = temp_dir("bad-pid");
    fs::write(dir.join("daemon.pid"), "abc\n").expect("write pid");
    let output = base_command(&dir).output().expect("run diagnostics");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("non-numeric PID"));
}

#[test]
fn diagnostics_tails_daemon_log_without_modifying_it() {
    let dir = temp_dir("log-tail");
    let log = dir.join("daemon.log");
    fs::write(&log, "first\nsecond\nTAIL_MARKER\n").expect("write log");
    let before = fs::read_to_string(&log).expect("before");
    let output = base_command(&dir)
        .env("MOO_DEV_DIAG_LOG_LINES", "2")
        .output()
        .expect("run diagnostics");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("tail_lines: 2"));
    assert!(stdout.contains("TAIL_MARKER"));
    assert_eq!(fs::read_to_string(&log).expect("after"), before);
}

#[test]
fn diagnostics_reports_missing_binaries() {
    let dir = temp_dir("missing-bins");
    let output = Command::new(script_path())
        .env("MOO_DEV_DAEMON_BIN", dir.join("missing-daemon"))
        .env("MOO_DEV_TUI_BIN", dir.join("missing-tui"))
        .env("MOO_DEV_DAEMON_LOG", dir.join("daemon.log"))
        .env("MOO_DEV_DAEMON_PID_FILE", dir.join("daemon.pid"))
        .env("MOO_IPC_SOCKET_PATH", dir.join("moo.sock"))
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1")
        .output()
        .expect("run diagnostics");
    assert!(
        output.status.success(),
        "non-strict diagnostics should complete"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("daemon binary missing"));
    assert!(stderr.contains("TUI binary missing"));
}
