use std::{fs, path::Path, path::PathBuf, time::Duration};

use moo::performance::{self, Metric, Timer};
use moo_tui_core::tui::{app::App, ipc::TuiIpcClient};
use ratatui::{backend::TestBackend, Terminal};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn visit_rs(dir: &Path, paths: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            visit_rs(&path, paths);
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            paths.push(path);
        }
    }
}

#[test]
fn performance_governance_document_exists_with_required_sections() {
    let document = fs::read_to_string(root().join("docs/performance_governance.md")).unwrap();
    for marker in [
        "## Baseline metrics",
        "## CPU and memory baseline",
        "## Allocation and clone review",
        "## Lock governance",
        "## Task and channel lifecycle",
        "## Daemon / TUI boundary impact",
        "## Phase checklist",
        "## Prohibited shortcuts",
    ] {
        assert!(
            document.contains(marker),
            "missing governance marker {marker}"
        );
    }
}

#[test]
fn performance_registry_aggregates_without_unbounded_samples() {
    performance::reset();
    performance::record(Metric::FrameRender, Duration::from_millis(2));
    performance::record(Metric::FrameRender, Duration::from_millis(4));
    let snapshot = performance::snapshot();
    let metric = snapshot.metrics[&Metric::FrameRender];
    assert_eq!(metric.samples, 2);
    assert_eq!(metric.total, Duration::from_millis(6));
    assert_eq!(metric.average(), Duration::from_millis(3));
    assert_eq!(metric.maximum, Duration::from_millis(4));
}

#[test]
fn representative_frame_render_stays_within_regression_budget() {
    let app = App::new(TuiIpcClient::new(
        "/tmp/performance-governance-missing.sock",
    ));
    let backend = TestBackend::new(160, 48);
    let mut terminal = Terminal::new(backend).unwrap();
    let timer = Timer::start(Metric::FrameRender);
    for _ in 0..200 {
        terminal
            .draw(|frame| moo_tui_core::tui::render::draw(frame, &app))
            .unwrap();
    }
    let elapsed = timer.finish();
    let average = elapsed / 200;
    assert!(
        average < Duration::from_millis(20),
        "representative frame average {average:?} exceeded 20ms"
    );
}

#[test]
fn renderer_and_tui_event_loop_have_no_blocking_io_or_async_locks() {
    let mut paths = Vec::new();
    visit_rs(&root().join("crates/moo-tui-core/src/tui"), &mut paths);
    for path in paths {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if name.ends_with("_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        if name.starts_with("render") || name == "app.rs" {
            for forbidden in [
                "tokio::time::sleep",
                ".lock().await",
                ".read().await",
                ".write().await",
                "TcpStream::connect",
                "UnixStream::connect",
            ] {
                assert!(
                    !source.contains(forbidden),
                    "{} contains UI blocking/lock token {forbidden}",
                    path.display()
                );
            }
            // BUGFIX-B01: the ONLY std::thread::sleep allowed in the event
            // loop is the bounded main-loop wakeup floor (<= 10ms, driven by
            // main_loop_remaining_sleep/MAIN_LOOP_MIN_PERIOD). It caps the
            // loop rate under event floods instead of busy-spinning; it is
            // not blocking I/O and not a lock.
            // GOV-009 sync: the wakeup-floor tokens and the single bounded
            // sleep moved to app_event_loop.rs (GOV-007); the invariant is
            // unchanged, only the scanned file.
            let is_event_loop = name == "app_event_loop.rs";
            if is_event_loop {
                assert!(
                    source.contains("main_loop_remaining_sleep")
                        && source.contains("MAIN_LOOP_MIN_PERIOD"),
                    "app_event_loop.rs must keep the bounded main-loop wakeup floor"
                );
            }
            if name == "app.rs" || is_event_loop {
                let bounded = source.split("std::thread::sleep").count().saturating_sub(1);
                assert!(
                    bounded <= 1,
                    "{name} must not add unbounded sleeps (found {bounded} std::thread::sleep)"
                );
            } else {
                assert!(
                    !source.contains("std::thread::sleep"),
                    "{name} must not contain std::thread::sleep"
                );
            }
        }
    }
}

#[test]
fn critical_async_transport_releases_pending_lock_before_network_await() {
    let source = fs::read_to_string(root().join("src/transport/tcp.rs")).unwrap();
    assert!(!source.contains("let mut pending = self.pending.lock().await;"));
    assert!(source.contains("self.pending.lock().await.insert"));
    assert!(source.contains("writer.write_all(&bytes)).await"));

    let supervised =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/opend_connection.rs"))
            .unwrap();
    assert!(!supervised.contains("let current = self.current.read().await;\n        client."));
}

#[test]
fn spawned_runtime_work_has_named_owner_or_shutdown_path() {
    let startup =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/startup.rs")).unwrap();
    assert!(startup.contains("pub(crate) struct StartupWorker"));
    assert!(startup.contains("generation: u64"));
    assert!(startup.contains("StartupEvent::Complete"));

    let live = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/ipc_live.rs")).unwrap();
    assert!(live.contains("impl Drop for TuiLiveUpdates"));
    assert!(live.contains("self.stop.store(true"));
    assert!(live.contains("handle.join()"));

    let supervisor =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/bin/moo-daemon/supervisor.rs"))
            .unwrap();
    assert!(supervisor.contains("shutdown.changed()"));
}
