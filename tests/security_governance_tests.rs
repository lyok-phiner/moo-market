//! Category: Governance.

use std::{fs, path::Path, path::PathBuf};

use moo::{
    ipc::{read_framed_message_checked, IpcFrameReadError},
    security::{redact_sensitive_text, write_private_atomic, PRIVATE_FILE_MODE},
    AppConfigOverrides,
};
use tokio::io::AsyncWriteExt;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    fn visit(dir: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, paths);
            } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                paths.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    visit(dir, &mut paths);
    paths.sort();
    paths
}

#[test]
fn sensitive_field_detection_covers_config_ipc_and_committed_inputs() {
    let config = fs::read_to_string(root().join("src/config/app_config.rs")).unwrap();
    let ipc = fs::read_to_string(root().join("src/ipc/message.rs")).unwrap();
    let forbidden_fields = [
        "pub password:",
        "pub passwd:",
        "pub secret:",
        "pub token:",
        "pub api_key:",
        "pub session_key:",
        "pub account_id:",
        "pub authorization:",
        "pub cookie:",
    ];
    for field in forbidden_fields {
        assert!(
            !config.to_ascii_lowercase().contains(field),
            "config contains {field}"
        );
        assert!(
            !ipc.to_ascii_lowercase().contains(field),
            "IPC contains {field}"
        );
    }

    for relative in ["config", "tests/fixtures"] {
        let directory = root().join(relative);
        if !directory.exists() {
            continue;
        }
        for path in rust_files_or_data(&directory) {
            let text = fs::read_to_string(&path)
                .unwrap_or_default()
                .to_ascii_lowercase();
            for marker in ["password =", "secret =", "token =", "api_key ="] {
                assert!(
                    !text.contains(marker),
                    "{} contains {marker}",
                    path.display()
                );
            }
        }
    }
}

fn rust_files_or_data(dir: &Path) -> Vec<PathBuf> {
    fn visit(dir: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, paths);
            } else {
                paths.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    visit(dir, &mut paths);
    paths
}

#[test]
fn log_and_diagnostic_writers_use_governed_private_helpers() {
    let production_files = rust_files(&root().join("src"));
    for path in production_files {
        let relative = path.strip_prefix(root()).unwrap().to_string_lossy();
        if relative == "src/security.rs" || path.to_string_lossy().contains("_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "std::fs::OpenOptions::new()",
            "OpenOptions::new()",
            "std::fs::File::create(",
        ] {
            assert!(
                !source.contains(forbidden),
                "{relative} bypasses private file governance with {forbidden}"
            );
        }
    }

    let diagnostic_sources = [
        "src/tui/benchmark_diagnostics.rs",
        "src/tui/industry_detail_diagnostics.rs",
        "src/tui/ipc_live.rs",
        "src/ipc/handlers_kline.rs",
        "src/tui/app_us_industry.rs",
    ];
    for relative in diagnostic_sources {
        let source = fs::read_to_string(root().join(relative)).unwrap();
        assert!(
            source.contains("append_private_bounded"),
            "{relative} is not bounded/private"
        );
    }
}

#[test]
fn redaction_removes_common_secret_values_and_bounds_output() {
    let input = "password=hunter2 token: abc123 authorization = BearerXYZ safe=value";
    let redacted = redact_sensitive_text(input, 256);
    assert!(!redacted.contains("hunter2"));
    assert!(!redacted.contains("abc123"));
    assert!(!redacted.contains("BearerXYZ"));
    assert!(redacted.contains("password=<redacted>"));
    assert!(redacted.contains("token: <redacted>"));
    assert!(redacted.contains("safe=value"));
    assert!(redact_sensitive_text(&"x".repeat(100), 12).chars().count() <= 13);
}

#[test]
fn configuration_rejects_secret_shaped_unknown_fields() {
    for field in ["password", "token", "api_key", "session_key", "account_id"] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        let document = format!("[daemon]\n{field} = \"do-not-accept\"\n");
        fs::write(&path, document).unwrap();
        let error = moo::load_app_config_from(Some(&path), true, AppConfigOverrides::default())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("unknown field"),
            "unexpected error for {field}: {error}"
        );
        assert!(!error.contains("do-not-accept"));
    }
}

#[tokio::test]
async fn ipc_rejects_oversized_input_before_body_allocation() {
    let (mut writer, mut reader) = tokio::io::duplex(16);
    writer.write_u32(4096).await.unwrap();
    drop(writer);
    let error = read_framed_message_checked(&mut reader, 64)
        .await
        .unwrap_err();
    match error {
        IpcFrameReadError::Malformed(error) => {
            let message = error.to_string();
            assert!(message.contains("exceeds max 64"));
            assert!(!message.contains("4096 bytes of payload"));
        }
        other => panic!("expected malformed frame, got {other:?}"),
    }
}

#[test]
fn error_paths_do_not_embed_config_values_or_backtraces() {
    let source = fs::read_to_string(root().join("src/config/app_config.rs")).unwrap();
    for forbidden in [
        "MOO_OPEND_HOST must",
        "MOO_IPC_SOCKET_PATH=",
        "MOO_SUBSCRIPTION_STATE_PATH=",
        "backtrace",
        "std::env::vars",
    ] {
        assert!(
            !source.contains(forbidden),
            "config error surface contains {forbidden}"
        );
    }
    let message = redact_sensitive_text("remote error token=super-secret", 128);
    assert_eq!(message, "remote error token=<redacted>");
}

#[cfg(unix)]
#[test]
fn private_atomic_files_use_owner_only_permissions_and_clean_temps() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("state.json");
    write_private_atomic(&path, br#"{"ok":true}"#).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, PRIVATE_FILE_MODE);
    assert_eq!(fs::read(&path).unwrap(), br#"{"ok":true}"#);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn dependency_and_unsafe_policy_is_enforced() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(
        !cargo.contains("git ="),
        "git dependencies require explicit exception"
    );
    assert!(
        !cargo.contains("version = \"*\""),
        "wildcard dependencies are prohibited"
    );
    assert!(root().join("Cargo.lock").exists());

    for path in rust_files(&root().join("src")) {
        let source = fs::read_to_string(&path).unwrap();
        if source.contains("unsafe {") {
            assert!(
                path.to_string_lossy().contains("tests") || source.contains("#[cfg(test)]"),
                "production unsafe requires a documented exception: {}",
                path.display()
            );
        }
    }
}

#[test]
fn security_registry_declares_lifecycle_and_file_controls() {
    let registry = fs::read_to_string(root().join("docs/security_data_registry.toml")).unwrap();
    for block in registry.split("[[data]]").skip(1) {
        for field in [
            "name = ",
            "class = ",
            "owner = ",
            "current_presence = ",
            "ipc_allowed = ",
            "log_allowed = ",
            "persistence_allowed = ",
            "diagnostic_allowed = ",
            "lifetime = ",
            "cleanup = ",
        ] {
            assert!(block.contains(field), "data block missing {field}: {block}");
        }
    }
    for block in registry.split("[[files]]").skip(1) {
        for field in [
            "owner = ",
            "writer = ",
            "mode_unix = \"0600\"",
            "bounded = ",
            "cleanup = ",
        ] {
            assert!(block.contains(field), "file block missing {field}: {block}");
        }
    }
}

#[test]
fn security_governance_covers_required_review_areas() {
    let document = fs::read_to_string(root().join("docs/security_governance.md")).unwrap();
    for marker in [
        "## Sensitive data classification",
        "## Credential protection",
        "## Log and diagnostic safety",
        "## Configuration safety",
        "## IPC data safety",
        "## Cache and persistence safety",
        "## File and socket permission policy",
        "## Dependency risk policy",
        "## Required phase report",
    ] {
        assert!(
            document.contains(marker),
            "missing governance marker {marker}"
        );
    }
}
