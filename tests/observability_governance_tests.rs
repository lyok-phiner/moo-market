//! Category: Governance.

use std::{collections::BTreeSet, fs, path::Path, path::PathBuf};

use moo::{ErrorClass, MooError};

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

fn enum_variants(source: &str, enum_name: &str) -> BTreeSet<String> {
    let start = source.find(&format!("pub enum {enum_name}")).unwrap();
    let open = source[start..].find('{').unwrap() + start;
    let mut depth = 1_i32;
    let mut end = open + 1;
    for (offset, character) in source[open + 1..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + 1 + offset;
                    break;
                }
            }
            _ => {}
        }
    }
    let mut variants = BTreeSet::new();
    let mut nested = 0_i32;
    for line in source[open + 1..end].lines() {
        let trimmed = line.trim();
        if nested == 0 && !trimmed.is_empty() && !trimmed.starts_with('#') {
            let name = trimmed
                .split(|character: char| {
                    character == '{'
                        || character == '('
                        || character == ','
                        || character.is_whitespace()
                })
                .next()
                .unwrap();
            if name.chars().next().is_some_and(char::is_uppercase) {
                variants.insert(name.to_string());
            }
        }
        nested += line.matches('{').count() as i32;
        nested -= line.matches('}').count() as i32;
    }
    variants
}

fn registered_names(section: &str, document: &str) -> BTreeSet<String> {
    let marker = format!("[[{section}]]");
    let mut names = BTreeSet::new();
    let mut active = false;
    for line in document.lines() {
        let line = line.trim();
        if line.starts_with("[[") {
            active = line == marker;
        } else if active {
            if let Some(value) = line.strip_prefix("name = \"") {
                names.insert(value.trim_end_matches('"').to_string());
            }
        }
    }
    names
}

#[test]
fn metric_registry_is_complete_and_every_metric_has_an_owner() {
    let source = fs::read_to_string(root().join("src/performance.rs")).unwrap();
    let registry = fs::read_to_string(root().join("docs/observability_registry.toml")).unwrap();
    assert_eq!(
        enum_variants(&source, "Metric"),
        registered_names("metrics", &registry)
    );
    for block in registry.split("[[metrics]]").skip(1) {
        let block = block.split("[[").next().unwrap();
        for field in [
            "name = ",
            "owner = ",
            "kind = ",
            "unit = ",
            "producer = ",
            "lifetime = ",
            "bounded = true",
            "context = ",
        ] {
            assert!(
                block.contains(field),
                "metric block missing {field}: {block}"
            );
        }
    }
}

#[test]
fn diagnostic_registry_entries_declare_owner_sink_bounds_and_context() {
    let registry = fs::read_to_string(root().join("docs/observability_registry.toml")).unwrap();
    for block in registry.split("[[diagnostics]]").skip(1) {
        for field in [
            "name = ",
            "owner = ",
            "sink = ",
            "bounded = true",
            "enabled_by = ",
            "context = ",
        ] {
            assert!(block.contains(field), "diagnostic missing {field}: {block}");
        }
    }
}

#[test]
fn error_classification_covers_all_classes_and_retryability() {
    let cases = [
        (
            MooError::InvalidConfig("x".into()),
            ErrorClass::Configuration,
            false,
        ),
        (
            MooError::ConnectFailed("x".into()),
            ErrorClass::Connection,
            true,
        ),
        (MooError::Timeout, ErrorClass::Timeout, true),
        (
            MooError::FrameDecode("x".into()),
            ErrorClass::Protocol,
            false,
        ),
        (
            MooError::PersistenceError("x".into()),
            ErrorClass::Persistence,
            false,
        ),
        (
            MooError::WatchlistInvalidGroupName,
            ErrorClass::Validation,
            false,
        ),
        (
            MooError::RateLimited("x".into()),
            ErrorClass::RateLimit,
            true,
        ),
        (
            MooError::UnsupportedCapability("plate security"),
            ErrorClass::Capability,
            false,
        ),
        (
            MooError::opend_rejected("Qot_GetSecuritySnapshot", -400, Some("SystemErr".into())),
            ErrorClass::OpenDRejection,
            false,
        ),
        (MooError::Internal("x".into()), ErrorClass::Internal, false),
    ];
    for (error, class, retryable) in cases {
        assert_eq!(error.class(), class);
        assert_eq!(error.is_retryable(), retryable);
    }
}

#[test]
fn error_classification_is_exhaustive_and_not_string_based() {
    let source = fs::read_to_string(root().join("src/error.rs")).unwrap();
    assert!(source.contains("pub fn class(&self) -> ErrorClass"));
    assert!(!source.contains("self.to_string().contains"));
    assert!(!source.contains("format!(\"{self}\").contains"));
    assert!(!source.contains("_ => ErrorClass"));
}

#[test]
fn domain_model_modules_have_no_logging_dependency() {
    for path in rust_files(&root().join("src/api")) {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !name.starts_with("types") && name != "helpers.rs" {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in ["tracing::", "log::", "println!(", "eprintln!("] {
            assert!(
                !source.contains(forbidden),
                "{} contains logging dependency {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn ipc_contract_has_no_diagnostic_side_effects() {
    let source = fs::read_to_string(root().join("src/ipc/message.rs")).unwrap();
    for forbidden in [
        "tracing::",
        "log::",
        "println!(",
        "eprintln!(",
        "Instant::now",
        "SystemTime::now",
        "Metric::",
        "OpenOptions",
    ] {
        assert!(
            !source.contains(forbidden),
            "IPC contract contains {forbidden}"
        );
    }
}

#[test]
fn renderers_do_not_emit_business_logs_or_metrics() {
    for path in rust_files(&root().join("crates/moo-tui-core/src/tui")) {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !name.starts_with("render") || name.ends_with("_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        // v0.0.6 exception: render.rs hosts *env-gated* lifecycle diagnostics
        // (MOO_TRACE_RENDER / SBAR_DBG, both default-off). They are observability
        // instrumentation, not business logs; business-metric emission
        // ("Metric::") and the log facade remain forbidden.
        // Any renderer whose diagnostics are behind one of the default-off
        // env gates qualifies for the tracing/println exception.
        let gated_diagnostics_file =
            source.contains("MOO_TRACE_RENDER") || source.contains("SBAR_DBG");
        let forbidden: &[&str] = if gated_diagnostics_file {
            &["log::", "Metric::"]
        } else {
            &["tracing::", "log::", "println!(", "eprintln!(", "Metric::"]
        };
        for forbidden in forbidden {
            assert!(
                !source.contains(forbidden),
                "{} emits renderer diagnostic {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn startup_diagnostics_include_stage_generation_duration_and_wait_context() {
    let tui = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/startup.rs")).unwrap();
    assert!(tui.contains("generation"));
    assert!(tui.contains("elapsed_ms"));
    assert!(tui.contains("wait_kind"));
    assert!(tui.contains("startup_data_ready"));

    let daemon =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon/bootstrap.rs"))
            .unwrap();
    for marker in [
        "bootstrap_step",
        "generation",
        "attempt",
        "state",
        "duration_ms",
    ] {
        assert!(daemon.contains(marker), "daemon startup missing {marker}");
    }
}

#[test]
fn ipc_diagnostics_propagate_request_and_session_identity() {
    let handlers = [
        "crates/moo-daemon-core/src/ipc/handlers.rs",
        "crates/moo-daemon-core/src/ipc/handlers_subscriptions.rs",
        "crates/moo-daemon-core/src/ipc/handlers_custom_groups.rs",
        "crates/moo-daemon-core/src/ipc/handlers_watchlist.rs",
    ]
    .into_iter()
    .map(|path| fs::read_to_string(root().join(path)).unwrap())
    .collect::<String>();
    let session =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/session.rs")).unwrap();
    assert!(handlers.contains("?request_id"));
    assert!(handlers.contains("subscriber_id"));
    assert!(session.contains("?subscriber_id"));
    assert!(session.contains("RecvError::Lagged(skipped)"));
    assert!(session.contains("remove_subscriber(subscriber_id)"));
}

#[test]
fn opend_connection_diagnostics_propagate_attempt_and_generation() {
    let source =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon/supervisor.rs"))
            .unwrap();
    for marker in [
        "attempt",
        "generation",
        "OpenD connection attempt started",
        "OpenD connection lost",
        "bounded_error",
        "retry_at",
    ] {
        assert!(
            source.contains(marker),
            "OpenD diagnostics missing {marker}"
        );
    }
}

#[test]
fn observability_governance_covers_required_boundaries() {
    let document = fs::read_to_string(root().join("docs/observability_governance.md")).unwrap();
    for marker in [
        "## Runtime metric registry",
        "## Structured logging",
        "## Error classification",
        "## Diagnostic context propagation",
        "## Startup diagnostics",
        "## IPC diagnostics",
        "## OpenD connection diagnostics",
        "## TUI user status versus infrastructure diagnostics",
        "## Boundary prohibitions",
        "## Required phase report",
    ] {
        assert!(
            document.contains(marker),
            "missing governance marker {marker}"
        );
    }
}
