//! Category: Governance.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn readiness_script() -> PathBuf {
    root().join("scripts/operational-readiness.py")
}

#[test]
fn health_registry_covers_daemon_tui_opend_ipc_tasks_and_resources() {
    let registry =
        fs::read_to_string(root().join("docs/operational_readiness_registry.toml")).unwrap();
    for signal in [
        "daemon_process",
        "opend_connection",
        "ipc_service",
        "startup_feed",
        "background_tasks",
        "tui_live_session",
        "resource_usage",
    ] {
        assert!(registry.contains(&format!("name = \"{signal}\"")));
    }
    for block in registry.split("[[health_signals]]").skip(1) {
        for field in [
            "owner = ",
            "source = ",
            "healthy = ",
            "degraded = ",
            "critical = ",
            "operator_action = ",
        ] {
            assert!(
                block.contains(field),
                "health signal missing {field}: {block}"
            );
        }
    }
}

#[test]
fn recovery_paths_are_explicit_and_preserve_safety_boundaries() {
    let registry =
        fs::read_to_string(root().join("docs/operational_readiness_registry.toml")).unwrap();
    for recovery in [
        "OpenD connection loss",
        "IPC disconnect or stall",
        "corrupted subscription state",
        "corrupted TUI preferences",
        "invalid configuration",
        "graceful shutdown",
    ] {
        assert!(registry.contains(&format!("name = \"{recovery}\"")));
    }
    let supervisor =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon/supervisor.rs"))
            .unwrap();
    for marker in [
        "OpenDConnectionState::Connecting",
        "OpenDConnectionState::Backoff",
        "OpenDConnectionState::Ready",
        "shutdown.changed()",
    ] {
        assert!(supervisor.contains(marker));
    }
    let tui = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/app_live.rs")).unwrap();
    assert!(tui.contains("record_recovery_attempt"));
    assert!(!tui.contains("GetSnapshot"));
}

#[test]
fn shutdown_cleanup_sequence_is_owned_and_bounded() {
    let runtime =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon/runtime.rs"))
            .unwrap();
    let order = [
        "shutdown started",
        "supervisor_shutdown_tx.send(true)",
        "push_routers.stop().await",
        "stop_drain_task(",
        "persist_current_subscriptions().await",
        "cleanup_socket_path(&socket_path)",
        "shutdown complete",
    ];
    let mut previous = 0;
    for marker in order {
        let position = runtime[previous..]
            .find(marker)
            .unwrap_or_else(|| panic!("missing {marker}"))
            + previous;
        assert!(position >= previous);
        previous = position;
    }
    assert!(runtime.contains("tokio::time::timeout(Duration::from_secs(1)"));
    let socket =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/lifecycle_socket.rs"))
            .unwrap();
    assert!(socket.contains("refusing to delete it"));
}

#[test]
fn diagnostic_output_is_bounded_redacted_and_excludes_private_file_contents() {
    let script = fs::read_to_string(readiness_script()).unwrap();
    for marker in [
        "MAX_LOG_BYTES",
        "MAX_LOG_LINES",
        "redact_line",
        "<redacted>",
        "file_metadata",
        "--version",
    ] {
        assert!(script.contains(marker));
    }
    for forbidden in [
        "read_text(encoding=\"utf-8\") for args.config",
        "subscription_state_contents",
        "preferences_contents",
        "os.environ.items()",
    ] {
        assert!(!script.contains(forbidden));
    }

    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("daemon.log");
    fs::write(&log, "safe line\ntoken=do-not-leak password:hunter2\n").unwrap();
    let bundle = directory.path().join("bundle");
    let output = Command::new(readiness_script())
        .args(["support-bundle", "--output"])
        .arg(&bundle)
        .args(["--log"])
        .arg(&log)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tail = fs::read_to_string(bundle.join("daemon-log-tail.txt")).unwrap();
    assert!(!tail.contains("do-not-leak"));
    assert!(!tail.contains("hunter2"));
    assert!(tail.contains("token=<redacted>"));
    assert!(tail.contains("password:<redacted>"));
    let snapshot = fs::read_to_string(bundle.join("health-snapshot.json")).unwrap();
    assert!(!snapshot.contains("safe line"));
}

#[test]
fn backup_verify_and_restore_round_trip_is_checksum_guarded() {
    let directory = tempfile::tempdir().unwrap();
    let config = directory.path().join("moo.toml");
    let state = directory.path().join("subscriptions.json");
    let prefs = directory.path().join("preferences.json");
    fs::write(&config, "[daemon]\nopend_port = 11111\n").unwrap();
    fs::write(&state, "[]\n").unwrap();
    fs::write(
        &prefs,
        "{\"version\":1,\"show_status\":false,\"show_detail\":false,\"last_group\":null}\n",
    )
    .unwrap();
    let backup = directory.path().join("backup");
    let create = Command::new(readiness_script())
        .args(["backup-create", "--output"])
        .arg(&backup)
        .args(["--config"])
        .arg(&config)
        .args(["--state"])
        .arg(&state)
        .args(["--preferences"])
        .arg(&prefs)
        .output()
        .unwrap();
    assert!(
        create.status.success(),
        "{}",
        String::from_utf8_lossy(&create.stderr)
    );
    assert!(Command::new(readiness_script())
        .args(["backup-verify", "--backup"])
        .arg(&backup)
        .status()
        .unwrap()
        .success());

    let restored = directory.path().join("restored-state.json");
    assert!(Command::new(readiness_script())
        .args(["backup-restore", "--backup"])
        .arg(&backup)
        .args(["--item", "subscription-state", "--destination"])
        .arg(&restored)
        .status()
        .unwrap()
        .success());
    assert_eq!(fs::read_to_string(&restored).unwrap(), "[]\n");
    assert_eq!(
        fs::metadata(&restored).unwrap().permissions().mode() & 0o777,
        0o600
    );

    fs::write(backup.join("files/subscriptions.json"), "[corrupt]").unwrap();
    assert!(!Command::new(readiness_script())
        .args(["backup-verify", "--backup"])
        .arg(&backup)
        .status()
        .unwrap()
        .success());
}

#[test]
fn restore_refuses_overwrite_without_explicit_force() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path().join("subscriptions.json");
    fs::write(&state, "[]").unwrap();
    let backup = directory.path().join("backup");
    assert!(Command::new(readiness_script())
        .args(["backup-create", "--output"])
        .arg(&backup)
        .args(["--state"])
        .arg(&state)
        .args(["--config"])
        .arg(directory.path().join("missing.toml"))
        .args(["--preferences"])
        .arg(directory.path().join("missing.json"))
        .status()
        .unwrap()
        .success());
    let destination = directory.path().join("destination.json");
    fs::write(&destination, "current").unwrap();
    let output = Command::new(readiness_script())
        .args(["backup-restore", "--backup"])
        .arg(&backup)
        .args(["--item", "subscription-state", "--destination"])
        .arg(&destination)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(destination).unwrap(), "current");
}

#[test]
fn operational_checklist_covers_maintenance_upgrade_rollback_and_incidents() {
    let document =
        fs::read_to_string(root().join("docs/operational_readiness_governance.md")).unwrap();
    for marker in [
        "## Health model",
        "## Failure recovery",
        "## Service lifecycle and graceful shutdown",
        "## Runtime diagnostics and support bundle",
        "## Backup and restore",
        "## Maintenance and upgrade checklist",
        "## Incident response",
        "## Operational readiness checklist",
        "## Required phase report",
    ] {
        assert!(
            document.contains(marker),
            "missing operational marker {marker}"
        );
    }
    for step in [
        "Detect:",
        "Stabilize:",
        "Collect:",
        "Diagnose:",
        "Recover:",
        "Verify:",
        "Communicate:",
        "Review:",
    ] {
        assert!(document.contains(step), "incident lifecycle missing {step}");
    }
}

#[test]
fn release_package_registers_operational_docs_and_tools() {
    let manifest = fs::read_to_string(root().join("docs/release_manifest.toml")).unwrap();
    for path in [
        "docs/operational_readiness_governance.md",
        "docs/operational_readiness_registry.toml",
        "docs/operational-runbook.md",
        "scripts/operational-readiness.py",
        "scripts/operational-readiness.sh",
        "scripts/diagnose-runtime.sh",
    ] {
        assert!(
            manifest.contains(&format!("path = \"{path}\"")),
            "release missing {path}"
        );
    }
}
