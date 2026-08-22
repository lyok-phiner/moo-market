//! moo-daemon lifecycle commands (S10): start / run / status / stop / restart / logs.
//!
//! Exit codes:
//!   0 success
//!   2 usage or config error
//!   3 duplicate active daemon (start) / not running (status, stop)
//!   4 child exited before readiness (start) / stale state (status, stop)
//!   5 startup timeout (start) / degraded (status)
//!   6 stop refused ambiguous ownership
//!   7 stop timeout / still running
//!   8 logs: no log file

use std::{
    fs,
    os::unix::fs::FileTypeExt,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use moo::MooError;
use moo_daemon_core::daemon::{runtime_paths, DEFAULT_SOCKET_PATH};

use super::{
    command_ops,
    probe::{probe_status, socket_has_live_owner},
    runtime::DaemonStartup,
    state::{read_identity, read_startup_status, runtime_dir},
};

/// Build the daemon tokio runtime and run the shared production runtime.
/// Lifecycle commands never enter a runtime; only the daemon itself does.
pub fn run_static_verification() -> Result<(), MooError> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| MooError::Internal(e.to_string()))?;
    runtime.block_on(async {
        let startup = DaemonStartup::resolve()?;
        let client = moo::MooClient::connect(startup.opend_config.clone()).await?;
        let _init = client.init_connect().await?;
        let repository =
            moo_daemon_core::daemon::static_metadata::OpenDStaticMetadataRepository::new(
                std::sync::Arc::new(client),
                std::env::var("MOO_STATIC_CACHE_PATH")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|_| {
                        moo_daemon_core::daemon::service::StaticMetadataRepositoryConfig::from_persistence_path(
                            &startup.runtime_config.subscription_state_path,
                        ).cache_path
                    }),
                moo_daemon_core::daemon::service::StaticMetadataRepositoryConfig::from_persistence_path(
                    &startup.runtime_config.subscription_state_path,
                ).scope,
            );
        println!("STATIC_VERIFY_BEGIN");
        println!("STATIC_VERIFY_SCOPE=default");
        println!("STATIC_VERIFY_CACHE_PATH={}", repository.path().display());
        match repository.get_snapshot().await {
            Ok(snapshot) => {
                println!("STATIC_VERIFY_SOURCE={:?}", snapshot.source);
                println!("STATIC_VERIFY_REVISION={}", snapshot.revision);
                println!("STATIC_VERIFY_GROUP_COUNT={}", snapshot.groups.len());
                println!(
                    "STATIC_VERIFY_UNIQUE_MEMBERSHIP_GROUPS={}",
                    snapshot.members_by_group.len()
                );
                println!("STATIC_VERIFY_RESULT=PASS");
            }
            Err(error) => {
                println!("STATIC_VERIFY_RESULT=FAIL");
                return Err(error);
            }
        }
        println!("STATIC_VERIFY_END");
        Ok(())
    })
}

pub fn run_daemon() -> Result<(), MooError> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            MooError::Internal(format!("failed to build daemon tokio runtime: {error}"))
        })?;
    runtime.block_on(async move {
        let startup = DaemonStartup::resolve()?;
        startup.run().await
    })
}

pub enum Dispatch {
    VerifyStaticCache,
    /// Run the daemon foreground (bare invocation, `run`, `start --foreground`).
    Daemon,
    /// A lifecycle command already completed with this exit code.
    Completed(i32),
}

struct Cli {
    command: String,
    foreground: bool,
    socket: Option<String>,
    runtime_dir: Option<String>,
    log_path: Option<String>,
    tail: Option<usize>,
    follow: bool,
}

pub fn parse(args: &[String]) -> Result<Dispatch, MooError> {
    let mut cli = Cli {
        command: String::new(),
        foreground: false,
        socket: None,
        runtime_dir: None,
        log_path: None,
        tail: None,
        follow: false,
    };
    let mut index = 0;
    if let Some(first) = args.first() {
        if !first.starts_with('-') {
            cli.command = first.clone();
            index = 1;
        }
    }
    while index < args.len() {
        match args[index].as_str() {
            "--foreground" => cli.foreground = true,
            "--socket" => {
                index += 1;
                cli.socket = args.get(index).cloned();
            }
            "--runtime-dir" => {
                index += 1;
                cli.runtime_dir = args.get(index).cloned();
            }
            "--log-path" => {
                index += 1;
                cli.log_path = args.get(index).cloned();
            }
            "--tail" => {
                index += 1;
                cli.tail = args
                    .get(index)
                    .and_then(|value| value.parse().ok())
                    .filter(|n| *n > 0);
            }
            "--follow" => cli.follow = true,
            other => {
                return Err(MooError::InvalidConfig(format!(
                    "unknown moo-daemon argument: {other}"
                )))
            }
        }
        index += 1;
    }
    if let Some(path) = cli.runtime_dir.clone() {
        std::env::set_var("MOO_DAEMON_RUNTIME_DIR", path);
    }
    if let Some(path) = cli.log_path.clone() {
        std::env::set_var("MOO_DAEMON_LOG_PATH", path);
    }
    match cli.command.as_str() {
        "verify-static-cache" => Ok(Dispatch::VerifyStaticCache),
        "" | "run" => Ok(Dispatch::Daemon),
        "start" if cli.foreground => Ok(Dispatch::Daemon),
        "start" => Ok(Dispatch::Completed(cmd_start(cli.socket))),
        "status" => Ok(Dispatch::Completed(command_ops::cmd_status())),
        "stop" => Ok(Dispatch::Completed(command_ops::cmd_stop(false))),
        "restart" => Ok(Dispatch::Completed(command_ops::cmd_restart())),
        "logs" => Ok(Dispatch::Completed(command_ops::cmd_logs(
            cli.tail, cli.follow,
        ))),
        other => Err(MooError::InvalidConfig(format!(
            "unknown moo-daemon command: {other}"
        ))),
    }
}

pub(super) fn resolve_socket(cli: Option<String>) -> PathBuf {
    if let Some(path) = cli {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Ok(path) = std::env::var("MOO_IPC_SOCKET_PATH") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Ok(config) = moo::load_app_config() {
        if !config.daemon.ipc_socket_path.as_os_str().is_empty() {
            return config.daemon.ipc_socket_path;
        }
    }
    PathBuf::from(DEFAULT_SOCKET_PATH)
}

pub(super) fn env_ms(name: &str, default: u64) -> Duration {
    Duration::from_millis(
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default),
    )
}

fn is_socket_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_socket())
        .unwrap_or(false)
}

fn print_ready(identity: &moo_daemon_core::daemon::DaemonIdentity, elapsed: Duration, opend: &str) {
    let runtime = runtime_dir();
    let status = read_startup_status(&runtime);
    let state = status.map(|s| s.state).unwrap_or_else(|| "ready".into());
    println!("moo-daemon ready");
    println!("pid={}", identity.pid);
    println!("socket={}", identity.socket_path);
    println!("runtime_dir={}", runtime.display());
    println!("log={}", identity.log_path);
    println!("state={state}");
    println!("opend_state={opend}");
    println!("ready_in_ms={}", elapsed.as_millis());
}

pub(super) fn cmd_start(socket_opt: Option<String>) -> i32 {
    let socket = resolve_socket(socket_opt);
    let log = moo_daemon_core::daemon::resolve_log_path();
    let start_timeout = env_ms("MOO_DAEMON_START_TIMEOUT_MS", 30_000);

    if socket.exists() {
        if !is_socket_file(&socket) {
            eprintln!(
                "moo-daemon start: refusing: {} exists and is not a Unix socket; log: {}",
                socket.display(),
                log.display()
            );
            return 2;
        }
        if socket_has_live_owner(&socket) {
            let extra = read_identity(&runtime_dir())
                .map(|id| format!(" (pid {})", id.pid))
                .unwrap_or_default();
            eprintln!(
                "moo-daemon start: another instance is already ready at {}{}; stop it explicitly first",
                socket.display(),
                extra
            );
            return 3;
        }
        // Stale socket: the daemon's prepare_socket_path removes it after the
        // same live-owner proof.
    }

    let log_dir = log.parent().unwrap_or_else(|| Path::new("."));
    if let Err(error) = fs::create_dir_all(log_dir) {
        eprintln!(
            "moo-daemon start: cannot create log directory {}: {error}",
            log_dir.display()
        );
        return 2;
    }
    let log_file = match moo::security::open_private_append(&log) {
        Ok(file) => file,
        Err(error) => {
            eprintln!(
                "moo-daemon start: cannot open log {}: {error}",
                log.display()
            );
            return 2;
        }
    };

    let mut child = match spawn_background(&socket, &log, log_file) {
        Ok(child) => child,
        Err(error) => {
            eprintln!("moo-daemon start: failed to spawn daemon: {error}");
            return 4;
        }
    };

    let poll = Duration::from_millis(100);
    let started = Instant::now();
    let deadline = started + start_timeout;
    loop {
        if let Ok(status) = probe_status(&socket) {
            let opend = format!("{:?}", status.opend.state);
            if let Some(identity) = read_identity(&runtime_dir()) {
                print_ready(&identity, started.elapsed(), &opend);
            } else {
                println!("moo-daemon ready");
            }
            return 0;
        }
        if let Ok(Some(exit)) = child.try_wait() {
            eprintln!(
                "moo-daemon start: daemon exited before readiness (status {exit}); log: {}",
                log.display()
            );
            cleanup_partial_state(&socket);
            return 4;
        }
        if Instant::now() >= deadline {
            eprintln!(
                "moo-daemon start: startup timed out after {}s; log: {}",
                start_timeout.as_secs_f64(),
                log.display()
            );
            terminate_child(&mut child);
            let _ = child.wait();
            cleanup_partial_state(&socket);
            return 5;
        }
        std::thread::sleep(poll);
    }
}

fn spawn_background(socket: &Path, log: &Path, log_file: fs::File) -> std::io::Result<Child> {
    let current = std::env::current_exe()?;
    let mut cmd = Command::new(current);
    cmd.arg("run");
    cmd.env("MOO_IPC_SOCKET_PATH", socket);
    cmd.env("MOO_DAEMON_RUNTIME_DIR", runtime_dir());
    cmd.env("MOO_DAEMON_LOG_PATH", log);
    cmd.stdin(Stdio::null());
    cmd.stdout(log_file.try_clone()?);
    cmd.stderr(log_file);
    // New process group: detached from the launching terminal's job control.
    cmd.process_group(0);
    cmd.spawn()
}

fn terminate_child(child: &mut Child) {
    let _ = child.kill();
}

pub(super) fn cleanup_partial_state(socket: &Path) {
    let paths = runtime_paths(&runtime_dir());
    for path in [&paths.status_file, &paths.pid_file, &paths.lock_file] {
        if let Ok(metadata) = fs::symlink_metadata(path) {
            if metadata.file_type().is_file() {
                let _ = fs::remove_file(path);
            }
        }
    }
    if socket.exists() && !socket_has_live_owner(socket) {
        let _ = fs::remove_file(socket);
    }
}
