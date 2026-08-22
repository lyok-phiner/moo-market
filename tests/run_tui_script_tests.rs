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
    repo_root().join("scripts/run-tui.sh")
}

fn capture_script_path() -> PathBuf {
    repo_root().join("scripts/p004-capture-real-kitty.sh")
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "moo-phase280-{name}-{}-{nanos}",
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
    write_executable(
        &daemon,
        r#"#!/usr/bin/env bash
set -euo pipefail
echo "daemon-start $MOO_IPC_SOCKET_PATH $MOO_SUBSCRIPTION_STATE_PATH" >> "$MOO_DEV_TEST_DAEMON_EVENTS"
if [ -n "${MOO_DEV_TEST_READY_FILE:-}" ]; then : > "$MOO_DEV_TEST_READY_FILE"; fi
trap 'echo daemon-term >> "$MOO_DEV_TEST_DAEMON_EVENTS"; exit 0' TERM
while true; do sleep 1; done
"#,
    );
    write_executable(
        &tui,
        r#"#!/usr/bin/env bash
set -euo pipefail
echo "tui $* socket=$MOO_IPC_SOCKET_PATH state=$MOO_SUBSCRIPTION_STATE_PATH" >> "$MOO_DEV_TEST_TUI_EVENTS"
exit 0
"#,
    );
    (daemon, tui)
}

fn base_command(dir: &Path) -> Command {
    let (daemon, tui) = fake_bins(dir);
    let mut cmd = Command::new(script_path());
    cmd.env("MOO_DEV_SKIP_BUILD", "1")
        .env("MOO_DEV_DAEMON_BIN", daemon)
        .env("MOO_DEV_TUI_BIN", tui)
        .env("MOO_DEV_DAEMON_LOG", dir.join("daemon.log"))
        .env("MOO_DEV_DAEMON_PID_FILE", dir.join("daemon.pid"))
        .env("MOO_IPC_SOCKET_PATH", dir.join("moo.sock"))
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_DAEMON_EVENTS", dir.join("daemon.events"))
        .env("MOO_DEV_TEST_TUI_EVENTS", dir.join("tui.events"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1")
        .env("MOO_DEV_READY_ATTEMPTS", "5")
        .env("MOO_DEV_READY_SLEEP", "0.05");
    cmd
}

#[test]
fn run_tui_script_resolves_repo_from_script_location() {
    let dir = temp_dir("resolve");
    let ready = dir.join("ready");
    let output = base_command(&dir)
        .current_dir("/")
        .env("MOO_DEV_TEST_READY_FILE", &ready)
        .output()
        .expect("run script");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("[check] repository"));
    assert!(stdout.contains("[tui] launching"));
}

#[test]
fn run_tui_script_fails_when_cargo_missing() {
    let dir = temp_dir("missing-cargo");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_MISSING_COMMAND", "cargo")
        .output()
        .expect("run script");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("required command 'cargo'"));
}

#[test]
fn run_tui_script_reports_opend_unreachable() {
    let dir = temp_dir("opend-unreachable");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "0")
        .output()
        .expect("run script");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("OpenD TCP check failed"));
    assert!(!dir.join("daemon.events").exists(), "daemon must not start");
}

#[test]
fn run_tui_script_warns_on_dirty_git_by_default() {
    let dir = temp_dir("dirty-warn");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_GIT_STATUS", " M fake")
        .env("MOO_DEV_TEST_READY_FILE", dir.join("ready"))
        .output()
        .expect("run script");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("git working tree is dirty"));
}

#[test]
fn run_tui_script_strict_mode_rejects_dirty_git() {
    let dir = temp_dir("dirty-strict");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_GIT_STATUS", " M fake")
        .env("MOO_DEV_REQUIRE_CLEAN_GIT", "1")
        .output()
        .expect("run script");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("rejects dirty git status"));
}

#[test]
fn run_tui_script_refuses_non_socket_at_socket_path() {
    let dir = temp_dir("non-socket");
    let socket = dir.join("moo.sock");
    fs::write(&socket, "not a socket").expect("write regular file");
    let output = base_command(&dir).output().expect("run script");
    assert!(!output.status.success());
    assert!(socket.exists(), "regular file must not be deleted");
    assert!(String::from_utf8_lossy(&output.stderr).contains("not a Unix socket"));
}

#[test]
fn run_tui_script_removes_only_stale_unix_socket() {
    let dir = temp_dir("stale-socket");
    let socket = dir.join("moo.sock");
    let listener = UnixListener::bind(&socket).expect("bind socket");
    drop(listener);
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_READY_FILE", dir.join("never-ready"))
        .env("MOO_DEV_TEST_EXIT_AFTER", "socket")
        .output()
        .expect("run script");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!socket.exists(), "stale socket should be removed");
}

#[test]
fn run_tui_script_reuses_ready_existing_daemon_and_does_not_stop_it() {
    let dir = temp_dir("reuse");
    let socket = dir.join("moo.sock");
    let ready = dir.join("ready");
    let (daemon, tui) = fake_bins(&dir);
    let mut child = Command::new(&daemon)
        .env("MOO_IPC_SOCKET_PATH", &socket)
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_DAEMON_EVENTS", dir.join("daemon.events"))
        .env("MOO_DEV_TEST_READY_FILE", &ready)
        .spawn()
        .expect("start daemon");
    let _listener = UnixListener::bind(&socket).expect("bind socket");
    fs::write(dir.join("daemon.pid"), child.id().to_string()).expect("pid");
    let output = Command::new(script_path())
        .env("MOO_DEV_SKIP_BUILD", "1")
        .env("MOO_DEV_DAEMON_BIN", &daemon)
        .env("MOO_DEV_TUI_BIN", &tui)
        .env("MOO_DEV_DAEMON_LOG", dir.join("daemon.log"))
        .env("MOO_DEV_DAEMON_PID_FILE", dir.join("daemon.pid"))
        .env("MOO_IPC_SOCKET_PATH", &socket)
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_DAEMON_EVENTS", dir.join("daemon.events"))
        .env("MOO_DEV_TEST_TUI_EVENTS", dir.join("tui.events"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1")
        .env("MOO_DEV_TEST_READY_FILE", &ready)
        .output()
        .expect("run script");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("reusing healthy moo-daemon"));
    assert!(child.id() > 0 && Path::new(&format!("/proc/{}", child.id())).exists());
    child.kill().expect("stop daemon");
    child.wait().expect("reap daemon");
}

#[test]
fn run_tui_script_retries_until_existing_daemon_becomes_ready() {
    let dir = temp_dir("reuse-retry");
    let socket = dir.join("moo.sock");
    let ready = dir.join("ready");
    let (daemon, tui) = fake_bins(&dir);
    let mut child = Command::new(&daemon)
        .env("MOO_IPC_SOCKET_PATH", &socket)
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_DAEMON_EVENTS", dir.join("daemon.events"))
        .spawn()
        .expect("daemon");
    fs::write(dir.join("daemon.pid"), child.id().to_string()).unwrap();
    let socket_for_thread = socket.clone();
    let ready_for_thread = ready.clone();
    let producer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let listener = UnixListener::bind(&socket_for_thread).unwrap();
        fs::write(ready_for_thread, "ready").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(listener);
    });
    let output = Command::new(script_path())
        .env("MOO_DEV_SKIP_BUILD", "1")
        .env("MOO_DEV_DAEMON_BIN", daemon)
        .env("MOO_DEV_TUI_BIN", tui)
        .env("MOO_DEV_DAEMON_LOG", dir.join("daemon.log"))
        .env("MOO_DEV_DAEMON_PID_FILE", dir.join("daemon.pid"))
        .env("MOO_IPC_SOCKET_PATH", &socket)
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1")
        .env("MOO_DEV_TEST_READY_FILE", &ready)
        .env("MOO_DEV_TEST_TUI_EVENTS", dir.join("tui.events"))
        // GOV-002: generous readiness budget so parallel workspace runs
        // (heavy CPU contention) cannot exhaust the retry window.
        .env("MOO_DEV_REUSE_READY_ATTEMPTS", "400")
        .env("MOO_DEV_REUSE_READY_SLEEP", "0.02")
        .output()
        .unwrap();
    producer.join().unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("IPC healthy on attempt="));
    assert!(stdout.contains("[tui] launching"));
    assert!(!fs::read_to_string(dir.join("daemon.events"))
        .unwrap()
        .contains("daemon-term"));
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn run_tui_script_rejects_unrelated_live_pid_without_killing_it() {
    let dir = temp_dir("unrelated-pid");
    let mut child = Command::new("sleep").arg("30").spawn().expect("sleep");
    fs::write(dir.join("daemon.pid"), child.id().to_string()).expect("pid");
    let output = base_command(&dir).output().expect("run script");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unrelated live process"));
    assert!(
        child.try_wait().expect("wait").is_none(),
        "unrelated process must survive"
    );
    child.kill().expect("cleanup");
}

#[test]
fn run_tui_script_rejects_live_expected_daemon_with_missing_socket() {
    let dir = temp_dir("missing-live-socket");
    let (daemon, tui) = fake_bins(&dir);
    let mut child = Command::new(&daemon)
        .env("MOO_IPC_SOCKET_PATH", dir.join("moo.sock"))
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_DAEMON_EVENTS", dir.join("daemon.events"))
        .spawn()
        .expect("daemon");
    fs::write(dir.join("daemon.pid"), child.id().to_string()).expect("pid");
    let output = Command::new(script_path())
        .env("MOO_DEV_SKIP_BUILD", "1")
        .env("MOO_DEV_DAEMON_BIN", daemon)
        .env("MOO_DEV_TUI_BIN", tui)
        .env("MOO_DEV_DAEMON_LOG", dir.join("daemon.log"))
        .env("MOO_DEV_DAEMON_PID_FILE", dir.join("daemon.pid"))
        .env("MOO_IPC_SOCKET_PATH", dir.join("moo.sock"))
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1")
        .env("MOO_DEV_REUSE_READY_ATTEMPTS", "2")
        .env("MOO_DEV_REUSE_READY_SLEEP", "0.01")
        .output()
        .expect("run script");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("remained alive but IPC did not become healthy"));
    assert!(stderr.contains("last_error=IPC socket path absent"));
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn p056_capture_contract_requires_and_accepts_diagnostics() {
    let missing_output = Command::new(capture_script_path())
        .env("MOO_P004_CAPTURE_CONTRACT_TEST", "1")
        .env("MOO_CAPTURE_ARTIFACT_PHASE", "P056")
        .env_remove("MOO_INPUT_TRACE")
        .env_remove("RUST_LOG")
        .output()
        .expect("run capture contract");
    assert!(!missing_output.status.success());

    let valid_output = Command::new(capture_script_path())
        .env("MOO_P004_CAPTURE_CONTRACT_TEST", "1")
        .env("MOO_CAPTURE_ARTIFACT_PHASE", "P056")
        .env("MOO_INPUT_TRACE", "1")
        .env(
            "RUST_LOG",
            "info,tui_input_trace=info,rs_benchmark_transaction=info",
        )
        .output()
        .expect("run capture contract");
    assert!(valid_output.status.success());
}

#[test]
fn run_tui_script_starts_daemon_waits_for_readiness_and_stops_owned_daemon() {
    let dir = temp_dir("start-stop");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_READY_FILE", dir.join("ready"))
        .env("MOO_DEV_TEST_EXIT_AFTER", "ready")
        .output()
        .expect("run script");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let events = fs::read_to_string(dir.join("daemon.events")).expect("events");
    assert!(events.contains("daemon-start"));
    assert!(events.contains("daemon-term"));
    assert!(
        !dir.join("daemon.pid").exists(),
        "pid file should be removed"
    );
}

#[test]
fn run_tui_script_prints_log_tail_on_startup_failure_and_preserves_log() {
    let dir = temp_dir("tail");
    let daemon = dir.join("bad-daemon");
    let tui = dir.join("moo-tui");
    write_executable(&daemon, "#!/usr/bin/env bash\necho TAILMARKER\nsleep 2\n");
    write_executable(&tui, "#!/usr/bin/env bash\nexit 1\n");
    let output = Command::new(script_path())
        .env("MOO_DEV_SKIP_BUILD", "1")
        .env("MOO_DEV_DAEMON_BIN", &daemon)
        .env("MOO_DEV_TUI_BIN", &tui)
        .env("MOO_DEV_DAEMON_LOG", dir.join("daemon.log"))
        .env("MOO_DEV_DAEMON_PID_FILE", dir.join("daemon.pid"))
        .env("MOO_IPC_SOCKET_PATH", dir.join("moo.sock"))
        .env("MOO_SUBSCRIPTION_STATE_PATH", dir.join("subs.json"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1")
        .env("MOO_DEV_READY_ATTEMPTS", "1")
        .env("MOO_DEV_READY_SLEEP", "0.01")
        .output()
        .expect("run script");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("TAILMARKER"));
    assert!(
        dir.join("daemon.log").exists(),
        "daemon log should be retained"
    );
}

#[test]
fn run_tui_script_launches_tui_with_matching_environment() {
    let dir = temp_dir("launch-env");
    let output = base_command(&dir)
        .env("MOO_DEV_TEST_READY_FILE", dir.join("ready"))
        .output()
        .expect("run script");
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tui_events = fs::read_to_string(dir.join("tui.events")).expect("tui events");
    assert!(tui_events.contains(&format!("socket={}", dir.join("moo.sock").display())));
    assert!(tui_events.contains(&format!("state={}", dir.join("subs.json").display())));
}

#[test]
fn run_tui_script_skip_build_requires_binaries() {
    let dir = temp_dir("skip-build");
    let output = Command::new(script_path())
        .env("MOO_DEV_SKIP_BUILD", "1")
        .env("MOO_DEV_DAEMON_BIN", dir.join("missing-daemon"))
        .env("MOO_DEV_TUI_BIN", dir.join("missing-tui"))
        .env("MOO_DEV_TEST_OPEND_REACHABLE", "1")
        .output()
        .expect("run script");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("daemon binary is not executable"));
}
