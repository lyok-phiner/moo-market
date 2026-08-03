//! Daemon runtime state directory, PID/lock safety, and identity verification (S10).
//!
//! The daemon process owns its runtime state: an exclusive lock, an atomic
//! PID identity record, and a startup-status file. PID files are never
//! authoritative on their own; every action verifies process liveness, process
//! identity (comm), and the process start time recorded at launch so PID reuse
//! cannot terminate an unrelated process.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::MooError;

pub const PID_FILE: &str = "moo-daemon.pid";
pub const LOCK_FILE: &str = "moo-daemon.lock";
pub const STATUS_FILE: &str = "startup-status.json";
pub const DEFAULT_SOCKET_PATH: &str = "/tmp/moo.sock";

/// Immutable identity record written atomically to `moo-daemon.pid`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonIdentity {
    pub pid: u32,
    pub token: String,
    pub start_unix_ms: u64,
    pub socket_path: String,
    pub log_path: String,
}

impl DaemonIdentity {
    /// Build an identity for the calling process.
    pub fn current(socket_path: &str, log_path: &str) -> Self {
        let pid = std::process::id();
        Self {
            pid,
            token: instance_token(pid),
            start_unix_ms: process_start_time_unix_ms(pid).unwrap_or_else(now_unix_ms),
            socket_path: socket_path.to_string(),
            log_path: log_path.to_string(),
        }
    }
}

/// Send a POSIX signal to a pid.
///
/// Documented exception to the unsafe policy: Rust std has no kill(2); the
/// single FFI call is narrow and callers MUST have verified the target is a
/// live, identity-matching moo-daemon process (see `verify_identity`) before
/// signaling, so PID reuse cannot terminate an unrelated process.
pub fn send_signal(pid: u32, signal: i32) {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe { kill(pid as i32, signal) };
}

pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn instance_token(pid: u32) -> String {
    let start = process_start_time_unix_ms(pid).unwrap_or_else(now_unix_ms);
    let nonce = now_unix_ms();
    format!("{pid:x}-{start:x}-{nonce:x}")
}

/// Resolve the runtime directory:
/// `$MOO_DAEMON_RUNTIME_DIR` -> `$XDG_RUNTIME_DIR/moo` -> `/tmp/moo-$UID`.
pub fn resolve_runtime_dir() -> PathBuf {
    if let Ok(path) = std::env::var("MOO_DAEMON_RUNTIME_DIR") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("moo");
        }
    }
    PathBuf::from(format!("/tmp/moo-{}", unsafe { libc_getuid() }))
}

/// Resolve the daemon log file path:
/// `$MOO_DAEMON_LOG_PATH` -> `$XDG_STATE_HOME/moo/logs/moo-daemon.log` ->
/// `~/.local/state/moo/logs/moo-daemon.log`.
pub fn resolve_log_path() -> PathBuf {
    if let Ok(path) = std::env::var("MOO_DAEMON_LOG_PATH") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Ok(xdg_state) = std::env::var("XDG_STATE_HOME") {
        if !xdg_state.trim().is_empty() {
            return PathBuf::from(xdg_state).join("moo/logs/moo-daemon.log");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".local/state/moo/logs/moo-daemon.log")
}

#[cfg(unix)]
unsafe fn libc_getuid() -> u32 {
    extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

#[cfg(not(unix))]
fn libc_getuid() -> u32 {
    0
}

/// The three runtime state files alongside a runtime directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonRuntimePaths {
    pub runtime_dir: PathBuf,
    pub pid_file: PathBuf,
    pub lock_file: PathBuf,
    pub status_file: PathBuf,
}

pub fn runtime_paths(runtime_dir: &Path) -> DaemonRuntimePaths {
    DaemonRuntimePaths {
        runtime_dir: runtime_dir.to_path_buf(),
        pid_file: runtime_dir.join(PID_FILE),
        lock_file: runtime_dir.join(LOCK_FILE),
        status_file: runtime_dir.join(STATUS_FILE),
    }
}

/// Create the runtime directory with mode 0700 and refuse unsafe paths.
pub fn ensure_private_dir(path: &Path) -> Result<(), MooError> {
    if path.as_os_str().is_empty() {
        return Err(MooError::InvalidConfig(
            "daemon runtime directory is empty".into(),
        ));
    }
    if path.file_name().is_none() {
        return Err(MooError::InvalidConfig(format!(
            "unsafe daemon runtime directory {}",
            path.display()
        )));
    }
    fs::create_dir_all(path).map_err(|error| {
        MooError::Internal(format!(
            "failed to create daemon runtime directory {}: {error}",
            path.display()
        ))
    })?;
    set_private_permissions(path)?;
    Ok(())
}

/// Set mode 0700 on a directory (Unix). Best effort on other platforms.
pub fn set_private_permissions(path: &Path) -> Result<(), MooError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|error| {
            MooError::Internal(format!(
                "failed to set private permissions on {}: {error}",
                path.display()
            ))
        })?;
    }
    let _ = path;
    Ok(())
}

/// Write bytes to a path with mode 0600 atomically (governed private helper).
pub fn write_file_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    crate::security::write_private_atomic(path, bytes)
}

pub fn write_pid_file(path: &Path, identity: &DaemonIdentity) -> io::Result<()> {
    let bytes = serde_json::to_vec(identity)
        .map_err(|error| io::Error::other(format!("encode pid file: {error}")))?;
    write_file_private(path, &bytes)
}

pub fn read_pid_file(path: &Path) -> Option<DaemonIdentity> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Outcome of verifying a recorded identity against the live process table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityCheck {
    /// Process alive, is moo-daemon, and matches the recorded start time.
    Ok,
    /// The recorded process no longer exists.
    ProcessGone,
    /// The recorded pid exists but is not a moo-daemon process (PID reuse).
    NotDaemon,
    /// The recorded pid exists but its start time differs (PID reuse).
    StartTimeMismatch,
    /// /proc was unavailable; treat conservatively.
    Unverifiable,
}

/// Verify that the recorded identity still refers to the same daemon process.
pub fn verify_identity(identity: &DaemonIdentity) -> IdentityCheck {
    let proc_path = format!("/proc/{}", identity.pid);
    let proc = Path::new(&proc_path);
    if !proc.exists() {
        return IdentityCheck::ProcessGone;
    }
    let comm = fs::read_to_string(proc.join("comm")).unwrap_or_default();
    if !comm.trim().eq_ignore_ascii_case("moo-daemon") {
        return IdentityCheck::NotDaemon;
    }
    match process_start_time_unix_ms(identity.pid) {
        Some(start) if start == identity.start_unix_ms => IdentityCheck::Ok,
        Some(_) => IdentityCheck::StartTimeMismatch,
        None => IdentityCheck::Unverifiable,
    }
}

/// Linux /proc start time (field 22) converted to unix milliseconds.
pub fn process_start_time_unix_ms(pid: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let close = stat.rfind(')')?;
        let rest = stat.get(close + 2..)?;
        // Field 22 overall == field 19 of the post-comm fields (state=0, ...).
        let starttime_ticks: u64 = rest.split_whitespace().nth(19)?.parse().ok()?;
        let btime_secs = boot_time_unix_secs()?;
        Some(btime_secs.saturating_add(starttime_ticks / 100) * 1000)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

#[cfg(target_os = "linux")]
fn boot_time_unix_secs() -> Option<u64> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    stat.lines().find_map(|line| {
        line.strip_prefix("btime ")
            .and_then(|value| value.trim().parse().ok())
    })
}

/// Outcome of an exclusive lock acquisition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    AlreadyRunning(u32),
    StaleCleared,
    Ambiguous,
    Io(String),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning(pid) => write!(f, "daemon already running with pid {pid}"),
            Self::StaleCleared => write!(f, "stale lock cleared"),
            Self::Ambiguous => write!(f, "lock file exists but is unreadable or ambiguous"),
            Self::Io(message) => write!(f, "lock io error: {message}"),
        }
    }
}

/// Exclusive daemon lock held while the daemon process is alive.
///
/// The lock file is created with `O_CREATE|O_EXCL` (atomic); an existing lock
/// is only cleared after identity verification proves its owner is gone.
/// Held by the file's existence (O_EXCL) plus removal on drop; the recorded
/// identity inside the file lets a later process prove the owner is gone.
pub struct DaemonLock {
    path: PathBuf,
}

impl DaemonLock {
    pub fn acquire(path: &Path, identity: &DaemonIdentity) -> Result<Self, LockError> {
        let mut retried = false;
        loop {
            match crate::security::create_private_exclusive(path) {
                Ok(mut file) => {
                    let bytes =
                        serde_json::to_vec(identity).map_err(|e| LockError::Io(e.to_string()))?;
                    file.write_all(&bytes)
                        .map_err(|e| LockError::Io(e.to_string()))?;
                    let _ = file.sync_all();
                    return Ok(Self {
                        path: path.to_path_buf(),
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let existing = read_pid_file(path);
                    let busy = match &existing {
                        Some(recorded) => verify_identity(recorded) == IdentityCheck::Ok,
                        None => true,
                    };
                    if busy {
                        return Err(match existing {
                            Some(recorded) => LockError::AlreadyRunning(recorded.pid),
                            None => LockError::Ambiguous,
                        });
                    }
                    if retried {
                        return Err(LockError::Ambiguous);
                    }
                    retried = true;
                    // Stale lock: the recorded owner is gone. Remove and retry.
                    let _ = fs::remove_file(path);
                }
                Err(error) => return Err(LockError::Io(error.to_string())),
            }
        }
    }
}

impl Drop for DaemonLock {
    fn drop(&mut self) {
        // The lock file is removed by the owner at shutdown; this is a
        // defensive best-effort for abnormal drops.
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
#[path = "runtime_state_tests.rs"]
mod tests;
