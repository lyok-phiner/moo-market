//! Run-mode daemon runtime state ownership (S10).
//!
//! The daemon process (foreground or background) owns the lock, PID identity,
//! and startup-status files. The launcher `moo-daemon start` only spawns the
//! child and waits for real IPC readiness; it never duplicates shutdown.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use moo::MooError;
use moo_daemon_core::daemon::{
    ensure_private_dir, read_pid_file, runtime_paths, write_file_private, write_pid_file,
    DaemonIdentity, DaemonLock, DaemonRuntimePaths, LockError,
};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StartupStatus {
    pub state: String,
    pub pid: u32,
    pub socket_path: String,
    pub log_path: String,
    pub started_at_unix_ms: u64,
    pub ready_at_unix_ms: Option<u64>,
    pub opend_state: String,
}

/// Runtime state owned by the running daemon process.
pub struct RunState {
    pub paths: DaemonRuntimePaths,
    pub identity: DaemonIdentity,
    _lock: DaemonLock,
    status: Arc<Mutex<Option<StartupStatus>>>,
}

impl RunState {
    /// Acquire lock + PID identity + starting status. Refuses a live duplicate.
    pub fn acquire(socket_path: &str, log_path: &str) -> Result<Self, MooError> {
        let runtime_dir = moo_daemon_core::daemon::resolve_runtime_dir();
        ensure_private_dir(&runtime_dir)?;
        let paths = runtime_paths(&runtime_dir);
        let identity = DaemonIdentity::current(socket_path, log_path);
        let lock =
            DaemonLock::acquire(&paths.lock_file, &identity).map_err(|error| match error {
                LockError::AlreadyRunning(pid) => MooError::Internal(format!(
                    "another moo-daemon is already running (pid {pid}); stop it explicitly first"
                )),
                other => MooError::Internal(format!("failed to acquire daemon lock: {other}")),
            })?;
        write_pid_file(&paths.pid_file, &identity).map_err(|error| {
            MooError::Internal(format!("failed to write daemon pid file: {error}"))
        })?;
        let status = StartupStatus {
            state: "starting".into(),
            pid: identity.pid,
            socket_path: socket_path.to_string(),
            log_path: log_path.to_string(),
            started_at_unix_ms: moo_daemon_core::daemon::now_unix_ms(),
            ready_at_unix_ms: None,
            opend_state: "connecting".into(),
        };
        let shared = Arc::new(Mutex::new(Some(status.clone())));
        write_status(&paths, &status).map_err(|error| {
            MooError::Internal(format!("failed to write startup status: {error}"))
        })?;
        Ok(Self {
            paths,
            identity,
            _lock: lock,
            status: shared,
        })
    }

    /// A cloneable handle for background tasks (status-file writes only).
    pub fn handle(&self) -> RunStateHandle {
        RunStateHandle {
            paths: self.paths.clone(),
            status: Arc::clone(&self.status),
        }
    }

    /// Remove status, PID, and lock files (socket removal stays in the runtime).
    pub fn cleanup(&self) {
        let _ = std::fs::remove_file(&self.paths.status_file);
        let _ = std::fs::remove_file(&self.paths.pid_file);
        let _ = std::fs::remove_file(&self.paths.lock_file);
    }
}

/// Cloneable status writer owned by background readiness tasks.
#[derive(Clone)]
pub struct RunStateHandle {
    paths: DaemonRuntimePaths,
    status: Arc<Mutex<Option<StartupStatus>>>,
}

impl RunStateHandle {
    pub fn mark_ready(&self, opend_state: &str) -> io::Result<()> {
        let mut guard = self.status.lock().expect("status lock");
        if let Some(status) = guard.as_mut() {
            status.state = "ready".into();
            status.ready_at_unix_ms = Some(moo_daemon_core::daemon::now_unix_ms());
            status.opend_state = opend_state.to_string();
            write_status(&self.paths, status)?;
        }
        Ok(())
    }
}

fn write_status(paths: &DaemonRuntimePaths, status: &StartupStatus) -> io::Result<()> {
    let bytes = serde_json::to_vec(status).map_err(|error| io::Error::other(error.to_string()))?;
    write_file_private(&paths.status_file, &bytes)
}

/// Read the current startup status for diagnostics.
pub fn read_startup_status(runtime_dir: &Path) -> Option<StartupStatus> {
    let paths = runtime_paths(runtime_dir);
    let bytes = std::fs::read(&paths.status_file).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Read the recorded daemon identity (pid file), if any.
pub fn read_identity(runtime_dir: &Path) -> Option<DaemonIdentity> {
    let paths = runtime_paths(runtime_dir);
    read_pid_file(&paths.pid_file)
}

pub fn runtime_dir() -> PathBuf {
    moo_daemon_core::daemon::resolve_runtime_dir()
}
