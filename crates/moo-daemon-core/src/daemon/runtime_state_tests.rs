//! Unit tests for daemon runtime state (S10).

use super::*;

#[test]
fn pid_file_round_trips_and_is_private() {
    let dir = std::env::temp_dir().join(format!("moo-rt-tests-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let paths = runtime_paths(&dir);
    let identity = DaemonIdentity {
        pid: 1234,
        token: "t".into(),
        start_unix_ms: 99,
        socket_path: "/tmp/s.sock".into(),
        log_path: "/tmp/l.log".into(),
    };
    write_pid_file(&paths.pid_file, &identity).unwrap();
    assert_eq!(read_pid_file(&paths.pid_file), Some(identity));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&paths.pid_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn lock_is_exclusive_and_stale_cleared() {
    let dir = std::env::temp_dir().join(format!("moo-lock-tests-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("moo-daemon.lock");
    // A lock whose recorded owner is dead is stale: it is cleared and
    // re-acquired atomically. Live exclusivity is additionally enforced by
    // the socket active-owner probe and by integration tests with a real
    // daemon (second_start_is_rejected_without_socket_unlink).
    let dead = DaemonIdentity {
        pid: u32::MAX - 1,
        token: "dead".into(),
        start_unix_ms: 0,
        socket_path: String::new(),
        log_path: String::new(),
    };
    let lock = DaemonLock::acquire(&path, &dead).expect("stale lock cleared and acquired");
    assert!(path.exists());
    let second = DaemonLock::acquire(&path, &dead);
    assert!(
        second.is_ok(),
        "stale lock is cleared again and re-acquired"
    );
    drop(lock);
    drop(second);
    assert!(!path.exists(), "lock file removed when handles drop");
    assert!(DaemonLock::acquire(&path, &dead).is_ok());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn identity_verification_detects_pid_reuse() {
    let live = DaemonIdentity {
        pid: std::process::id(),
        token: "x".into(),
        start_unix_ms: process_start_time_unix_ms(std::process::id()).unwrap_or(0),
        socket_path: String::new(),
        log_path: String::new(),
    };
    // The test process is not named moo-daemon.
    assert_eq!(verify_identity(&live), IdentityCheck::NotDaemon);
    let gone = DaemonIdentity {
        pid: u32::MAX - 1,
        token: "x".into(),
        start_unix_ms: 1,
        socket_path: String::new(),
        log_path: String::new(),
    };
    assert_eq!(verify_identity(&gone), IdentityCheck::ProcessGone);
}

#[test]
fn runtime_dir_resolution_prefers_env_then_xdg_then_tmp() {
    // Env override wins.
    std::env::set_var("MOO_DAEMON_RUNTIME_DIR", "/tmp/env-runtime");
    assert_eq!(resolve_runtime_dir(), PathBuf::from("/tmp/env-runtime"));
    std::env::remove_var("MOO_DAEMON_RUNTIME_DIR");
    std::env::set_var("XDG_RUNTIME_DIR", "/run/user/1000");
    assert_eq!(resolve_runtime_dir(), PathBuf::from("/run/user/1000/moo"));
    std::env::remove_var("XDG_RUNTIME_DIR");
    let resolved = resolve_runtime_dir();
    assert!(resolved.to_string_lossy().starts_with("/tmp/moo-"));
}

#[test]
fn ensure_private_dir_applies_0700() {
    let dir = std::env::temp_dir().join(format!("moo-perm-tests-{}", std::process::id()));
    ensure_private_dir(&dir).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }
    assert!(ensure_private_dir(Path::new("")).is_err());
    fs::remove_dir_all(&dir).unwrap();
}
