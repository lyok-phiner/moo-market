//! Bounded runtime precondition checks for TUI startup and operator diagnosis.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::FileTypeExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeHealthStatus {
    Pass,
    Fail,
    Warn,
    NotProbed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeHealthErrorCategory {
    Configuration,
    Compatibility,
    SocketMissing,
    SocketPermission,
    ConnectionRefused,
    Timeout,
    ProtocolMismatch,
    OpenDUnavailable,
    PermissionDenied,
    ApiError,
    EmptyResponse,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHealthCheck {
    pub name: String,
    pub status: RuntimeHealthStatus,
    pub mandatory: bool,
    pub message: String,
    pub elapsed_ms: u128,
    pub error_category: Option<RuntimeHealthErrorCategory>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHealthReport {
    pub checks: Vec<RuntimeHealthCheck>,
    pub mandatory_passed: bool,
}

impl RuntimeHealthReport {
    pub fn failed_check(&self) -> Option<&RuntimeHealthCheck> {
        self.checks
            .iter()
            .find(|check| check.mandatory && check.status == RuntimeHealthStatus::Fail)
    }
    pub fn print_compact(&self) {
        for check in &self.checks {
            let mark = match check.status {
                RuntimeHealthStatus::Pass => "✓",
                RuntimeHealthStatus::Warn => "!",
                RuntimeHealthStatus::NotProbed => "-",
                RuntimeHealthStatus::Fail => "✗",
            };
            println!(
                "{mark} {} {} ({}ms)",
                check.name, check.message, check.elapsed_ms
            );
        }
    }
}

fn check(
    name: &str,
    mandatory: bool,
    started: Instant,
    status: RuntimeHealthStatus,
    message: String,
    category: Option<RuntimeHealthErrorCategory>,
) -> RuntimeHealthCheck {
    RuntimeHealthCheck {
        name: name.to_string(),
        mandatory,
        status,
        message,
        elapsed_ms: started.elapsed().as_millis(),
        error_category: category,
    }
}

pub fn run(socket_path: &str, probe_symbol: Option<&crate::Security>) -> RuntimeHealthReport {
    let mut checks = Vec::new();
    let config_started = Instant::now();
    let config = crate::load_app_config();
    checks.push(match config {
        Ok(config) => check(
            "Configuration",
            true,
            config_started,
            RuntimeHealthStatus::Pass,
            format!(
                "OpenD {}:{}; socket {}",
                config.daemon.opend_host, config.daemon.opend_port, socket_path
            ),
            None,
        ),
        Err(error) => check(
            "Configuration",
            true,
            config_started,
            RuntimeHealthStatus::Fail,
            error.to_string(),
            Some(RuntimeHealthErrorCategory::Configuration),
        ),
    });

    let socket_started = Instant::now();
    let socket_path_ref = Path::new(socket_path);
    let socket_check = match std::fs::metadata(socket_path_ref) {
        Ok(metadata) if metadata.file_type().is_socket() => check(
            "Daemon socket",
            true,
            socket_started,
            RuntimeHealthStatus::Pass,
            socket_path.to_string(),
            None,
        ),
        Ok(_) => check(
            "Daemon socket",
            true,
            socket_started,
            RuntimeHealthStatus::Fail,
            "path exists but is not a Unix socket".into(),
            Some(RuntimeHealthErrorCategory::SocketPermission),
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => check(
            "Daemon socket",
            true,
            socket_started,
            RuntimeHealthStatus::Fail,
            format!("No socket at {socket_path}"),
            Some(RuntimeHealthErrorCategory::SocketMissing),
        ),
        Err(error) => check(
            "Daemon socket",
            true,
            socket_started,
            RuntimeHealthStatus::Fail,
            error.to_string(),
            Some(RuntimeHealthErrorCategory::SocketPermission),
        ),
    };
    checks.push(socket_check);

    if checks
        .iter()
        .any(|c| c.mandatory && c.status == RuntimeHealthStatus::Fail)
    {
        checks.push(check(
            "Daemon connection",
            true,
            Instant::now(),
            RuntimeHealthStatus::Fail,
            "not attempted because configuration/socket failed".into(),
            Some(RuntimeHealthErrorCategory::ConnectionRefused),
        ));
        return finish(checks);
    }

    let connection_started = Instant::now();
    let socket = socket_path.to_string();
    let status_result = crate::client::with_ipc_runtime(|runtime| {
        runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(2),
                crate::client::get_status(&socket, &crate::JsonIpcCodec),
            )
            .await
        })
    });
    let status = match status_result {
        Ok(Ok(status)) => {
            checks.push(check(
                "Daemon connection",
                true,
                connection_started,
                RuntimeHealthStatus::Pass,
                "status request succeeded".into(),
                None,
            ));
            Some(status)
        }
        Ok(Err(error)) => {
            checks.push(check(
                "Daemon connection",
                true,
                connection_started,
                RuntimeHealthStatus::Fail,
                error,
                Some(RuntimeHealthErrorCategory::ConnectionRefused),
            ));
            None
        }
        Err(_) => {
            checks.push(check(
                "Daemon connection",
                true,
                connection_started,
                RuntimeHealthStatus::Fail,
                "status request timed out after 2s".into(),
                Some(RuntimeHealthErrorCategory::Timeout),
            ));
            None
        }
    };
    let Some(status) = status else {
        return finish(checks);
    };

    let opend_started = Instant::now();
    let (opend_status, opend_message) = match status.opend.state {
        crate::OpenDConnectionState::Ready { .. } => (
            RuntimeHealthStatus::Pass,
            "daemon reports OpenD ready".to_string(),
        ),
        crate::OpenDConnectionState::Connecting { attempt } => (
            RuntimeHealthStatus::Fail,
            format!("daemon still connecting (attempt {attempt})"),
        ),
        crate::OpenDConnectionState::Backoff { last_error, .. } => (
            RuntimeHealthStatus::Fail,
            format!("daemon OpenD backoff: {last_error}"),
        ),
        crate::OpenDConnectionState::Disconnected => (
            RuntimeHealthStatus::Fail,
            "daemon reports OpenD disconnected".into(),
        ),
        crate::OpenDConnectionState::ShuttingDown => {
            (RuntimeHealthStatus::Fail, "daemon is shutting down".into())
        }
    };
    checks.push(check(
        "OpenD connection",
        true,
        opend_started,
        opend_status,
        opend_message,
        (opend_status == RuntimeHealthStatus::Fail)
            .then_some(RuntimeHealthErrorCategory::OpenDUnavailable),
    ));
    checks.push(check(
        "Quote API",
        false,
        Instant::now(),
        RuntimeHealthStatus::NotProbed,
        "daemon status does not expose quote permission independently".into(),
        None,
    ));
    checks.push(check(
        "Market permission",
        false,
        Instant::now(),
        RuntimeHealthStatus::NotProbed,
        "permission is reported only by quote API responses".into(),
        None,
    ));
    let timeline_message = probe_symbol.map_or_else(
        || "no probe symbol configured".into(),
        |symbol| {
            format!(
                "probe deferred for {} to avoid acquiring a long-lived lease",
                crate::api::helpers::format_symbol(symbol)
            )
        },
    );
    checks.push(check(
        "Timeline capability",
        false,
        Instant::now(),
        RuntimeHealthStatus::NotProbed,
        timeline_message,
        None,
    ));
    checks.push(check(
        "Timeline request readiness",
        false,
        Instant::now(),
        RuntimeHealthStatus::NotProbed,
        "not probed; no safe symbol-independent Timeline request exists".into(),
        None,
    ));
    finish(checks)
}

pub fn doctor(socket_path: &str) -> bool {
    let report = run(socket_path, None);
    println!(
        "RUNTIME_HEALTH mandatory_passed={}",
        report.mandatory_passed
    );
    report.print_compact();
    if let Some(failed) = report.failed_check() {
        eprintln!(
            "Runtime unavailable\n\nFailed check: {}\n\nReason: {}",
            failed.name, failed.message
        );
    }
    report.mandatory_passed
}

pub fn startup_gate(socket_path: &str, mode: &str) -> bool {
    let report = run(socket_path, None);
    tracing::info!(mandatory_passed = report.mandatory_passed, checks = ?report.checks, mode, "RUNTIME_HEALTH");
    if !report.mandatory_passed {
        report.print_compact();
        if let Some(failed) = report.failed_check() {
            eprintln!("\nRuntime unavailable\n\nFailed check: {}\n\nReason: {}\n\nSuggested action: Start the daemon and retry.", failed.name, failed.message);
        }
        return false;
    }
    match compatibility_check(socket_path, mode) {
        Ok(()) => true,
        Err(message) => {
            eprintln!("Runtime compatibility rejected (mode={mode}): {message}");
            false
        }
    }
}

fn compatibility_check(socket_path: &str, mode: &str) -> Result<(), String> {
    let hello = crate::client::with_ipc_runtime(|runtime| {
        runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(2),
                crate::client::get_daemon_hello(socket_path, &crate::JsonIpcCodec),
            )
            .await
            .map_err(|_| "daemon hello timed out".to_string())?
        })
    })?;
    if hello.protocol_major != 1 {
        return Err(format!(
            "protocol major {} is unsupported",
            hello.protocol_major
        ));
    }
    for schema in ["ipc-v1", "timeline-v2"] {
        if !hello.schema_versions.iter().any(|value| value == schema) {
            return Err(format!("required schema {schema} is missing"));
        }
    }
    for capability in [
        "timeline-snapshot-replay",
        "selected-symbol-rs-benchmark-policy",
        "cumulative-rs-v2",
        "subscription-lease-semantics",
    ] {
        if !hello.capabilities.iter().any(|value| value == capability) {
            return Err(format!("required capability {capability} is missing"));
        }
    }
    if mode == "debug" && hello.build_commit != crate::release::BUILD_IDENTITY.build_commit {
        return Err(format!(
            "debug build identity mismatch: daemon={} tui={}",
            hello.build_commit,
            crate::release::BUILD_IDENTITY.build_commit
        ));
    }
    if mode == "live" && hello.build_commit != crate::release::BUILD_IDENTITY.build_commit {
        eprintln!("WARNING: live daemon build differs: daemon_commit={} tui_commit={}; protocol compatibility accepted", hello.build_commit, crate::release::BUILD_IDENTITY.build_commit);
    }
    Ok(())
}

fn finish(checks: Vec<RuntimeHealthCheck>) -> RuntimeHealthReport {
    let mandatory_passed = checks
        .iter()
        .filter(|check| check.mandatory)
        .all(|check| check.status == RuntimeHealthStatus::Pass);
    RuntimeHealthReport {
        checks,
        mandatory_passed,
    }
}
