//! 000S.10 — background daemon command and process management contracts.
//!
//! Every test uses an isolated temporary runtime directory, socket, and log
//! path so the operator's real daemon is never touched.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_moo-daemon")
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("moo-s10-{name}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct TestEnv {
    dir: PathBuf,
    socket: PathBuf,
    runtime: PathBuf,
    log: PathBuf,
}

impl TestEnv {
    fn new(name: &str) -> Self {
        let dir = temp_dir(name);
        let env = Self {
            socket: dir.join("moo.sock"),
            runtime: dir.join("runtime"),
            log: dir.join("moo-daemon.log"),
            dir,
        };
        fs::create_dir_all(&env.runtime).unwrap();
        env
    }
    fn vars(&self) -> Vec<(&'static str, String)> {
        vec![
            ("MOO_IPC_SOCKET_PATH", self.socket.display().to_string()),
            ("MOO_DAEMON_RUNTIME_DIR", self.runtime.display().to_string()),
            ("MOO_DAEMON_LOG_PATH", self.log.display().to_string()),
            ("MOO_DAEMON_START_TIMEOUT_MS", "15000".into()),
            (
                "MOO_SUBSCRIPTION_STATE_PATH",
                self.dir.join("subs.json").display().to_string(),
            ),
            ("MOO_CONFIG", "/nonexistent/moo-s10-config.toml".into()),
            ("MOO_OPEND_HOST", "127.0.0.1".into()),
            ("MOO_OPEND_PORT", "59999".into()),
            ("MOO_OPEND_RETRY_INITIAL_MS", "100".into()),
            ("MOO_OPEND_RETRY_MAX_MS", "500".into()),
            ("MOO_LOG_LEVEL", "warn".into()),
        ]
    }
    fn run(&self, args: &[&str], extra: &[(&str, String)]) -> Output {
        let mut cmd = Command::new(bin());
        cmd.args(args).envs(self.vars());
        for (key, value) in extra {
            cmd.env(key, value);
        }
        cmd.output().expect("run moo-daemon command")
    }
}

fn probe_status(socket: &Path) -> Result<(), String> {
    moo::client::with_ipc_runtime(|rt| {
        rt.block_on(async move {
            let response = moo::client::send_recv(
                &socket.display().to_string(),
                &moo::JsonIpcCodec,
                moo::IpcRequest::GetStatus {
                    request_id: Some(1),
                },
            )
            .await?;
            match response {
                moo::IpcResponse::Status { .. } => Ok(()),
                other => Err(format!("unexpected status response: {other:?}")),
            }
        })
    })
}

fn wait_ready(env: &TestEnv, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    // GOV-036: readiness observation is driven by the OS listener-accept
    // result (the same contract the daemon itself uses to mark
    // startup-status ready), verified by the full IPC handshake only once
    // the socket accepts. Poll quantum is adaptive (5→50ms) instead of a
    // fixed 50ms sleep; the upper deadline is unchanged.
    let mut backoff = Duration::from_millis(5);
    while Instant::now() < deadline {
        if std::os::unix::net::UnixStream::connect(&env.socket).is_ok() {
            // Stage 2: preserve the full IPC read/verify assertion.
            if probe_status(&env.socket).is_ok() {
                return true;
            }
        }
        std::thread::sleep(backoff);
        backoff = backoff.saturating_mul(2).min(Duration::from_millis(50));
    }
    false
}

fn wait_gone(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    // GOV-036: same adaptive poll quantum as wait_ready; deadline unchanged.
    let mut backoff = Duration::from_millis(5);
    while Instant::now() < deadline {
        if !Path::new(&format!("/proc/{pid}")).exists() {
            return true;
        }
        std::thread::sleep(backoff);
        backoff = backoff.saturating_mul(2).min(Duration::from_millis(50));
    }
    false
}

fn runtime_files(env: &TestEnv) -> Vec<PathBuf> {
    ["moo-daemon.pid", "moo-daemon.lock", "startup-status.json"]
        .iter()
        .map(|name| env.runtime.join(name))
        .collect()
}

fn assert_runtime_state_absent(env: &TestEnv) {
    for file in runtime_files(env) {
        assert!(
            !file.exists(),
            "runtime file must be removed: {}",
            file.display()
        );
    }
    assert!(
        !env.socket.exists(),
        "socket must be removed: {}",
        env.socket.display()
    );
}

fn start_background(env: &TestEnv) -> Output {
    let output = env.run(&["start"], &[]);
    assert!(
        output.status.success(),
        "start failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(wait_ready(env, Duration::from_secs(15)));
    output
}

fn read_pid(env: &TestEnv) -> u32 {
    let content = fs::read_to_string(env.runtime.join("moo-daemon.pid")).unwrap();
    let value: moo_daemon_core::daemon::DaemonIdentity =
        serde_json::from_str(&content).expect("valid pid file");
    value.pid
}

#[test]
fn daemon_start_background_returns_after_readiness() {
    let env = TestEnv::new("start");
    let started = Instant::now();
    let output = env.run(&["start"], &[]);
    let elapsed = started.elapsed();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("ready"), "stdout={stdout}");
    assert!(stdout.contains("pid"), "stdout={stdout}");
    assert!(stdout.contains(&env.socket.display().to_string()));
    assert!(wait_ready(&env, Duration::from_secs(5)));
    assert!(elapsed < Duration::from_secs(20), "start took {elapsed:?}");
    assert!(env.runtime.join("moo-daemon.pid").exists());
    assert!(env.runtime.join("startup-status.json").exists());
    // Cleanup
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn daemon_start_foreground_remains_attached() {
    let env = TestEnv::new("foreground");
    let mut child = Command::new(bin())
        .arg("run")
        .envs(env.vars())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn run");
    assert!(
        wait_ready(&env, Duration::from_secs(15)),
        "run must become IPC-ready without detaching"
    );
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "run must remain attached"
    );
    assert!(wait_ready(&env, Duration::from_secs(15)));
    // Foreground child never wrote a detached pid file via the launcher; the
    // run process itself owns runtime state.
    assert!(env.runtime.join("moo-daemon.pid").exists());
    unsafe { libc_kill(child.id() as i32, 15) };
    let _ = child.wait();
    assert!(wait_gone(child.id(), Duration::from_secs(15)));
    assert_runtime_state_absent(&env);
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}
#[allow(dead_code)]
unsafe fn libc_kill(pid: i32, sig: i32) {
    unsafe { kill(pid, sig) };
}

#[test]
fn daemon_status_reports_pid_socket_and_health() {
    let env = TestEnv::new("status");
    start_background(&env);
    let output = env.run(&["status"], &[]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("running"));
    assert!(
        stdout.contains(&env.runtime.join("moo-daemon.pid").display().to_string())
            || stdout.contains("pid")
    );
    assert!(stdout.contains(&env.socket.display().to_string()));
    assert!(stdout.contains(&env.log.display().to_string()));
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn daemon_stop_gracefully_removes_runtime_state() {
    let env = TestEnv::new("stop");
    let output = start_background(&env);
    let pid = read_pid(&env);
    assert!(env.run(&["stop"], &[]).status.success());
    assert!(wait_gone(pid, Duration::from_secs(15)));
    assert_runtime_state_absent(&env);
    let status = env.run(&["status"], &[]);
    assert!(
        !status.status.success(),
        "status after stop must be non-zero"
    );
    let _ = output;
}

#[test]
fn daemon_restart_changes_pid_and_restores_readiness() {
    let env = TestEnv::new("restart");
    start_background(&env);
    let first = read_pid(&env);
    let output = env.run(&["restart"], &[]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(wait_ready(&env, Duration::from_secs(15)));
    let second = read_pid(&env);
    assert_ne!(first, second);
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn second_start_is_rejected_without_socket_unlink() {
    let env = TestEnv::new("dup");
    start_background(&env);
    let pid = read_pid(&env);
    let second = env.run(&["start"], &[]);
    assert!(!second.status.success(), "second start must be rejected");
    assert_eq!(second.status.code(), Some(3));
    assert!(env.socket.exists(), "active socket must not be unlinked");
    assert!(
        Path::new(&format!("/proc/{pid}")).exists(),
        "first daemon must survive"
    );
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn stale_pid_is_recovered_safely() {
    let env = TestEnv::new("stale-pid");
    start_background(&env);
    let pid = read_pid(&env);
    assert!(env.run(&["stop"], &[]).status.success());
    assert!(wait_gone(pid, Duration::from_secs(15)));
    // Recreate a stale pid file pointing at a dead pid.
    let identity = moo_daemon_core::daemon::DaemonIdentity {
        pid,
        token: "stale-token".into(),
        start_unix_ms: 0,
        socket_path: env.socket.display().to_string(),
        log_path: env.log.display().to_string(),
    };
    fs::write(
        env.runtime.join("moo-daemon.pid"),
        serde_json::to_vec(&identity).unwrap(),
    )
    .unwrap();
    let output = env.run(&["start"], &[]);
    assert!(
        output.status.success(),
        "stale pid must be recovered: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(wait_ready(&env, Duration::from_secs(15)));
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn stale_socket_is_recovered_safely() {
    let env = TestEnv::new("stale-socket");
    start_background(&env);
    let pid = read_pid(&env);
    // Force kill leaves the socket behind.
    unsafe { libc_kill(pid as i32, 9) };
    assert!(wait_gone(pid, Duration::from_secs(15)));
    assert!(
        env.socket.exists(),
        "precondition: socket remains after SIGKILL"
    );
    let output = env.run(&["start"], &[]);
    assert!(
        output.status.success(),
        "stale socket must be recovered: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(wait_ready(&env, Duration::from_secs(15)));
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn pid_reuse_cannot_kill_unrelated_process() {
    let env = TestEnv::new("pid-reuse");
    // Point the pid file at this test process with a wrong start time and a
    // non-daemon identity; stop must refuse to terminate it.
    let identity = moo_daemon_core::daemon::DaemonIdentity {
        pid: std::process::id(),
        token: "other-token".into(),
        start_unix_ms: 1,
        socket_path: env.socket.display().to_string(),
        log_path: env.log.display().to_string(),
    };
    fs::write(
        env.runtime.join("moo-daemon.pid"),
        serde_json::to_vec(&identity).unwrap(),
    )
    .unwrap();
    let output = env.run(&["stop"], &[]);
    assert!(
        !output.status.success(),
        "stop must refuse ambiguous ownership"
    );
    assert!(Path::new(&format!("/proc/{}", std::process::id())).exists());
}

#[test]
fn startup_failure_returns_nonzero_and_log_path() {
    let env = TestEnv::new("fail");
    fs::write(&env.socket, "not a socket").unwrap();
    let output = env.run(&["start"], &[]);
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}{stderr}");
    assert!(
        combined.contains(&env.log.display().to_string()),
        "log path must be reported: {combined}"
    );
}

#[test]
fn startup_timeout_cleans_partial_state() {
    let env = TestEnv::new("timeout");
    let output = env.run(
        &["start"],
        &[
            ("MOO_DAEMON_START_TIMEOUT_MS", "400".into()),
            ("MOO_DAEMON_STARTUP_DELAY_MS", "5000".into()),
        ],
    );
    assert!(!output.status.success(), "start must fail on timeout");
    assert_eq!(output.status.code(), Some(5));
    // The launcher terminates its child and cleans partial state.
    std::thread::sleep(Duration::from_millis(300));
    for file in runtime_files(&env) {
        assert!(
            !file.exists(),
            "partial state must be cleaned: {}",
            file.display()
        );
    }
    assert!(!env.socket.exists());
}

#[test]
fn stop_timeout_does_not_claim_success() {
    let env = TestEnv::new("stop-timeout");
    let extra = [("MOO_DAEMON_SHUTDOWN_DELAY_MS", "5000".into())];
    let start = env.run(&["start"], &extra);
    assert!(
        start.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&start.stderr)
    );
    let pid = read_pid(&env);
    let output = env.run(&["stop"], &[("MOO_DAEMON_STOP_TIMEOUT_MS", "300".into())]);
    assert!(
        !output.status.success(),
        "stop must not claim success on timeout"
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        combined.contains("still running"),
        "must report still running: {combined}"
    );
    // The daemon completes its graceful shutdown on its own.
    assert!(wait_gone(pid, Duration::from_secs(20)));
    std::thread::sleep(Duration::from_millis(300));
    assert_runtime_state_absent(&env);
}

#[test]
fn tui_exit_leaves_background_daemon_running_and_reconnect_works() {
    let env = TestEnv::new("tui");
    start_background(&env);
    let pid = read_pid(&env);
    // The TUI is connect-only; the daemon binary's own commands must not stop
    // it. Simulate attach/detach with repeated status probes.
    for _ in 0..5 {
        assert!(probe_status(&env.socket).is_ok());
    }
    assert!(Path::new(&format!("/proc/{pid}")).exists());
    // A fresh start must be rejected while the background daemon lives.
    assert!(!env.run(&["start"], &[]).status.success());
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn runtime_directory_permissions_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let env = TestEnv::new("perms");
    start_background(&env);
    let mode = fs::metadata(&env.runtime).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "runtime dir must be 0700, got {mode:o}");
    for name in ["moo-daemon.pid", "moo-daemon.lock", "startup-status.json"] {
        let path = env.runtime.join(name);
        if path.exists() {
            let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(file_mode, 0o600, "{name} must be 0600, got {file_mode:o}");
        }
    }
    assert!(env.run(&["stop"], &[]).status.success());
}

#[test]
fn scripts_delegate_to_daemon_cli() {
    let start = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/start-daemon.sh"),
    )
    .unwrap();
    let stop = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/stop-daemon.sh"),
    )
    .unwrap();
    assert!(
        start.contains("moo-daemon") && start.contains("start"),
        "start script must delegate"
    );
    assert!(
        stop.contains("moo-daemon") && stop.contains("stop"),
        "stop script must delegate"
    );
    assert!(
        !start.contains("kill -TERM"),
        "no shell-owned shutdown in scripts"
    );
}

#[test]
fn daemon_start_foreground_is_equivalent_to_run_subcommand() {
    let env = TestEnv::new("fg-eq");
    let mut child = Command::new(bin())
        .args(["start", "--foreground"])
        .envs(env.vars())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn foreground start");
    assert!(
        wait_ready(&env, Duration::from_secs(15)),
        "foreground start must become IPC-ready without detaching"
    );
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "foreground start must remain attached"
    );
    assert!(wait_ready(&env, Duration::from_secs(15)));
    unsafe { libc_kill(child.id() as i32, 15) };
    let _ = child.wait();
    assert!(wait_gone(child.id(), Duration::from_secs(15)));
    assert_runtime_state_absent(&env);
}

#[test]
fn logs_command_reports_path_and_tail() {
    let env = TestEnv::new("logs");
    let before = env.run(&["logs"], &[]);
    assert!(
        !before.status.success(),
        "logs before first start must fail clearly"
    );
    start_background(&env);
    let after = env.run(&["logs", "--tail", "5"], &[]);
    assert!(
        after.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&after.stderr)
    );
    assert!(String::from_utf8_lossy(&after.stdout).contains(&env.log.display().to_string()));
    assert!(env.run(&["stop"], &[]).status.success());
}
