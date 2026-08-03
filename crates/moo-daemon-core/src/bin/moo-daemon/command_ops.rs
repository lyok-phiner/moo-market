//! moo-daemon lifecycle command operations: status / stop / restart / logs (S10).

use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    time::{Duration, Instant},
};

use moo_daemon_core::daemon::{read_pid_file, runtime_paths, verify_identity, IdentityCheck};

use super::{
    probe::{probe_status, socket_has_live_owner},
    state::runtime_dir,
};

pub(super) fn process_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

pub(super) fn cmd_status() -> i32 {
    let socket = super::command::resolve_socket(None);
    let paths = runtime_paths(&runtime_dir());
    let Some(identity) = read_pid_file(&paths.pid_file) else {
        if socket.exists() && socket_has_live_owner(&socket) {
            eprintln!(
                "moo-daemon: degraded: IPC socket is live but PID state is missing at {}",
                paths.pid_file.display()
            );
            return 5;
        }
        println!("moo-daemon: stopped");
        return 3;
    };
    match verify_identity(&identity) {
        IdentityCheck::Ok => {}
        IdentityCheck::ProcessGone => {
            println!(
                "moo-daemon: stopped (stale pid file {} cleaned)",
                identity.pid
            );
            let _ = fs::remove_file(&paths.pid_file);
            let _ = fs::remove_file(&paths.lock_file);
            return 3;
        }
        _ => {
            eprintln!(
                "moo-daemon: refused: pid {} exists but is not a matching moo-daemon process (possible PID reuse)",
                identity.pid
            );
            return 6;
        }
    }
    let uptime =
        moo_daemon_core::daemon::now_unix_ms().saturating_sub(identity.start_unix_ms) / 1000;
    match probe_status(&socket) {
        Ok(status) => {
            println!("moo-daemon: running");
            println!("pid={}", identity.pid);
            println!("socket={}", identity.socket_path);
            println!("runtime_dir={}", runtime_dir().display());
            println!("log={}", identity.log_path);
            println!("uptime_secs={uptime}");
            println!("daemon_epoch={}-{}", identity.pid, identity.start_unix_ms);
            println!("opend_state={:?}", status.opend.state);
            0
        }
        Err(error) => {
            eprintln!(
                "moo-daemon: degraded: process pid {} is alive but IPC is unavailable: {error}",
                identity.pid
            );
            println!("socket={}", identity.socket_path);
            println!("log={}", identity.log_path);
            5
        }
    }
}

pub(super) fn cmd_stop(allow_not_running: bool) -> i32 {
    let paths = runtime_paths(&runtime_dir());
    let socket = super::command::resolve_socket(None);
    let stop_timeout = super::command::env_ms("MOO_DAEMON_STOP_TIMEOUT_MS", 15_000);
    let Some(identity) = read_pid_file(&paths.pid_file) else {
        if allow_not_running {
            return 3;
        }
        println!(
            "moo-daemon: stopped (no pid file at {})",
            paths.pid_file.display()
        );
        return 3;
    };
    match verify_identity(&identity) {
        IdentityCheck::Ok => {}
        IdentityCheck::ProcessGone => {
            println!("moo-daemon: already stopped (stale pid file cleaned)");
            let _ = fs::remove_file(&paths.pid_file);
            let _ = fs::remove_file(&paths.lock_file);
            if socket.exists() && !socket_has_live_owner(&socket) {
                let _ = fs::remove_file(&socket);
            }
            return 3;
        }
        _ => {
            eprintln!(
                "moo-daemon stop: refusing ambiguous ownership: pid {} is not a matching live moo-daemon process",
                identity.pid
            );
            return 6;
        }
    }

    let pid = identity.pid;
    moo_daemon_core::daemon::send_signal(pid, 15);
    let deadline = Instant::now() + stop_timeout;
    while process_alive(pid) {
        if Instant::now() >= deadline {
            let escalate = std::env::var("MOO_DAEMON_STOP_ESCALATE").as_deref() == Ok("1");
            if escalate {
                moo_daemon_core::daemon::send_signal(pid, 9);
                let kill_deadline = Instant::now() + Duration::from_secs(5);
                while process_alive(pid) && Instant::now() < kill_deadline {
                    std::thread::sleep(Duration::from_millis(100));
                }
                eprintln!(
                    "moo-daemon stop: shutdown exceeded {}s; escalated to SIGKILL",
                    stop_timeout.as_secs_f64()
                );
                super::command::cleanup_partial_state(&socket);
                return 7;
            }
            eprintln!(
                "moo-daemon stop: daemon pid {pid} is still running after {}s; not claiming success (set MOO_DAEMON_STOP_ESCALATE=1 to force)",
                stop_timeout.as_secs_f64()
            );
            return 7;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Process gone: verify runtime state cleanup, cleaning leftovers only after
    // proof the recorded owner is dead.
    let cleanup_deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < cleanup_deadline {
        if !paths.pid_file.exists()
            && !paths.lock_file.exists()
            && !paths.status_file.exists()
            && !socket.exists()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if !process_alive(pid) {
        super::command::cleanup_partial_state(&socket);
    }
    println!("moo-daemon stopped pid={pid}");
    0
}

pub(super) fn cmd_restart() -> i32 {
    let stop = cmd_stop(true);
    if stop != 0 && stop != 3 {
        return stop;
    }
    super::command::cmd_start(None)
}

pub(super) fn cmd_logs(tail: Option<usize>, follow: bool) -> i32 {
    let log = moo_daemon_core::daemon::resolve_log_path();
    println!("log={}", log.display());
    if !log.exists() {
        eprintln!(
            "moo-daemon logs: no log file at {}; start the daemon first",
            log.display()
        );
        return 8;
    }
    let mut file = match fs::File::open(&log) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("moo-daemon logs: cannot open {}: {error}", log.display());
            return 8;
        }
    };
    let limit = tail.unwrap_or(2_000);
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start_offset = total.saturating_sub((limit as u64) * 512);
    let _ = file.seek(SeekFrom::Start(start_offset));
    let mut content = Vec::new();
    let _ = file.read_to_end(&mut content);
    let text = String::from_utf8_lossy(&content);
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(limit);
    for line in &lines[from..] {
        println!("{line}");
    }
    if follow {
        let mut offset = start_offset + content.len() as u64;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            if let Ok(mut f) = fs::File::open(&log) {
                let len = f.metadata().map(|m| m.len()).unwrap_or(offset);
                if len > offset {
                    let _ = f.seek(SeekFrom::Start(offset));
                    let mut chunk = Vec::new();
                    if f.read_to_end(&mut chunk).is_ok() {
                        print!("{}", String::from_utf8_lossy(&chunk));
                        let _ = std::io::stdout().flush();
                    }
                    offset = len;
                }
            }
        }
    }
    0
}
