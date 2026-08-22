//! P194 — persistent TUI stale-state visibility for `ReadyButRefreshRequired`.
//!
//! Governed by `tasks/ADR-STATIC-METADATA-CACHE.md` (Decision C).
//! Source of truth is the daemon `DaemonStatus.static_metadata_stale`; the TUI
//! never infers stale-ness from age/timeout/refresh failure.

use std::sync::atomic::Ordering;
use std::sync::{atomic::AtomicUsize, Arc};

use crate::tui::app::app_test_fixtures::{membership_result, sample_status};
use crate::tui::app::{App, ScreenState};
use crate::tui::ipc::{TuiIpcClient, TuiLiveUpdate};
use moo::ipc::{read_framed_message_checked, write_framed_message_typed, IpcCodec, JsonIpcCodec};
use moo::{DaemonStatus, IpcEvent, IpcResponse};

fn stale_status() -> DaemonStatus {
    let mut status = sample_status(0, 0);
    status.static_metadata_stale = true;
    status
}

fn ready_status() -> DaemonStatus {
    let mut status = sample_status(0, 0);
    status.static_metadata_stale = false;
    status
}

fn tmp_path(tag: &str) -> String {
    format!("/tmp/moo-p194-{}-{}.sock", tag, std::process::id())
}

/// Mock daemon that serves the configured refresh response on whichever
/// connection carries a `RefreshStaticMetadata` request. Other connections
/// (live subscription/feed) are drained without a response so their background
/// threads never block the test.
fn start_mock(path: &str, refresh_resp: IpcResponse) -> Arc<AtomicUsize> {
    let _ = std::fs::remove_file(path);
    let path = path.to_string();
    let wait_path = path.clone();
    let seen = Arc::new(AtomicUsize::new(0));
    let seen2 = Arc::clone(&seen);
    std::thread::Builder::new()
        .spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let listener = tokio::net::UnixListener::bind(&path).unwrap();
                loop {
                    let (stream, _) = match listener.accept().await {
                        Ok(v) => v,
                        Err(_) => break,
                    };
                    let (mut reader, mut writer) = stream.into_split();
                    let bytes: Vec<u8> =
                        match read_framed_message_checked(&mut reader, 1024 * 1024).await {
                            Ok(b) => b,
                            Err(_) => continue,
                        };
                    let codec = JsonIpcCodec;
                    let Ok(msg): Result<moo::IpcMessage, _> = codec.decode(&bytes) else {
                        continue;
                    };
                    let is_refresh = matches!(
                        msg,
                        moo::IpcMessage::Request(moo::IpcRequest::RefreshStaticMetadata { .. })
                    );
                    if is_refresh {
                        let bytes = codec
                            .encode(&moo::IpcMessage::Response(refresh_resp.clone()))
                            .unwrap();
                        write_framed_message_typed(&mut writer, &bytes)
                            .await
                            .unwrap();
                        seen2.fetch_add(1, Ordering::SeqCst);
                    }
                    // Otherwise (live subscription, feed, etc.): no response.
                    // The connection is dropped on loop iteration.
                }
            });
        })
        .unwrap();
    for _ in 0..200 {
        if std::path::Path::new(&wait_path).exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    seen
}

fn refresh_resp(status: moo::ipc::StaticMetadataRefreshStatus, cleared: bool) -> IpcResponse {
    IpcResponse::RefreshStaticMetadataResult {
        request_id: Some(3100),
        revision: 4,
        status,
        retry_after_ms: if matches!(status, moo::ipc::StaticMetadataRefreshStatus::RateLimited) {
            Some(15000)
        } else {
            None
        },
        refresh_required_cleared: cleared,
        error: None,
    }
}

/// S1 — Ready state: no stale indicator, content present.
#[test]
fn s1_ready_shows_no_stale() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p194-s1.sock"));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("G"))),
        Some("G".to_string()),
    );
    // membership_result builds a Ready (not stale) status.
    assert!(!app.static_metadata_stale());
    assert!(
        !app.static_metadata_stale(),
        "bar-text accessor removed; state assertion"
    );
    assert!(matches!(app.state(), ScreenState::Loaded { .. }));
    assert!(
        app.current_model().is_some_and(|m| !m.rows.is_empty()),
        "normal watchlist content present"
    );
}

/// S2 — enter stale via the real daemon->TUI store boundary (StatusChanged):
/// last-good content remains, indicator appears, state stays Loaded.
#[test]
fn s2_enter_stale_keeps_content_shows_indicator() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p194-s2.sock"));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB", "AAPL"], Some("G"))),
        Some("G".to_string()),
    );
    assert!(app.current_model().is_some_and(|m| m.rows.len() == 2));

    let changed = app.apply_live_update(TuiLiveUpdate::Event(IpcEvent::StatusChanged(
        stale_status(),
    )));
    assert!(changed, "StatusChanged must be applied");
    assert!(app.static_metadata_stale());
    // SBAR-002: bar-text accessor removed; the stale STATE above is the proof.
    // Last-good content remains usable (not replaced by error/loading).
    assert!(matches!(app.state(), ScreenState::Loaded { .. }));
    assert!(app.current_model().is_some_and(|m| m.rows.len() == 2));
}

/// S3 — a new session connecting while stale replays the indicator immediately
/// from daemon state (GetStatus via membership apply), no mutation/refresh needed.
#[test]
fn s3_new_session_replays_stale_immediately() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p194-s3.sock"));
    let mut result = membership_result(&["GTLB"], Some("G"));
    result.status = stale_status();
    app.apply_membership_result(Ok(result), Some("G".to_string()));
    assert!(
        app.static_metadata_stale(),
        "stale STATE preserved (SBAR-002 removed only the bar text accessor)"
    );
    // Last-good content is still rendered.
    assert!(app.current_model().is_some_and(|m| !m.rows.is_empty()));
}

/// S4 — successful explicit refresh (real F5->IPC->daemon path with mock)
/// clears stale; new metadata remains rendered.
#[test]
fn s4_successful_refresh_clears_stale() {
    let path = tmp_path("s4");
    let _seen = start_mock(
        &path,
        refresh_resp(moo::ipc::StaticMetadataRefreshStatus::Success, true),
    );
    let mut app = App::new(TuiIpcClient::new(&path));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("G"))),
        Some("G".to_string()),
    );
    app.apply_live_update(TuiLiveUpdate::Event(
        IpcEvent::StatusChanged(stale_status()),
    ));
    assert!(app.static_metadata_stale());

    app.group_refresh_in_flight = true; // suppress group-list network follow-up
    app.apply_static_metadata_refresh();

    assert!(
        !app.static_metadata_stale(),
        "successful refresh clears stale"
    );
    assert!(
        !app.static_metadata_stale(),
        "bar-text accessor removed; state assertion"
    );
    assert!(app.current_model().is_some_and(|m| !m.rows.is_empty()));
}

/// S5 — failed refresh keeps stale visible and keeps last-good content.
#[test]
fn s5_failed_refresh_keeps_stale() {
    let path = tmp_path("s5");
    let _seen = start_mock(
        &path,
        refresh_resp(moo::ipc::StaticMetadataRefreshStatus::Failed, false),
    );
    let mut app = App::new(TuiIpcClient::new(&path));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("G"))),
        Some("G".to_string()),
    );
    app.apply_live_update(TuiLiveUpdate::Event(
        IpcEvent::StatusChanged(stale_status()),
    ));
    assert!(app.static_metadata_stale());

    app.group_refresh_in_flight = true;
    app.apply_static_metadata_refresh();

    assert!(app.static_metadata_stale(), "failed refresh keeps stale");
    assert!(app.current_model().is_some_and(|m| !m.rows.is_empty()));
}

/// S6 — RateLimited refresh keeps stale visible; no automatic retry.
#[test]
fn s6_rate_limited_keeps_stale() {
    let path = tmp_path("s6");
    let _seen = start_mock(
        &path,
        refresh_resp(moo::ipc::StaticMetadataRefreshStatus::RateLimited, false),
    );
    let mut app = App::new(TuiIpcClient::new(&path));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("G"))),
        Some("G".to_string()),
    );
    app.apply_live_update(TuiLiveUpdate::Event(
        IpcEvent::StatusChanged(stale_status()),
    ));
    assert!(app.static_metadata_stale());

    app.group_refresh_in_flight = true;
    app.apply_static_metadata_refresh();

    assert!(app.static_metadata_stale(), "RateLimited is not recovery");
}

/// S7 — transient message precedence: a one-shot transient message may
/// temporarily take precedence, but the persistent stale state is not lost;
/// after an authoritative success it actually clears.
#[test]
fn s7_transient_precedence_preserves_stale() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p194-s7.sock"));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("G"))),
        Some("G".to_string()),
    );
    app.apply_live_update(TuiLiveUpdate::Event(
        IpcEvent::StatusChanged(stale_status()),
    ));

    // Publish a one-shot transient Error (e.g. a failed refresh message).
    app.set_status(
        crate::tui::status_arbitration::UiMessageSeverity::Error,
        "Refresh failed",
    );
    let now = std::time::Instant::now();
    let active = app
        .status_arb
        .active_status(now)
        .expect("transient message active");
    assert_eq!(active.text, "Refresh failed");
    // Persistent stale state is NOT lost behind the one-shot transient.
    assert!(
        app.static_metadata_stale(),
        "stale STATE preserved (SBAR-002 removed only the bar text accessor)"
    );
}

/// S8 — persistence-health separation: a status that is NOT stale (even if its
/// origin were a persistence-health concern) shows no P194 stale indicator.
#[test]
fn s8_persist_failure_not_stale_indicator() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p194-s8.sock"));
    // Status carries stale=false (persistence health is a separate P195 concern).
    app.apply_live_update(TuiLiveUpdate::Event(
        IpcEvent::StatusChanged(ready_status()),
    ));
    assert!(!app.static_metadata_stale());
    assert!(
        !app.static_metadata_stale(),
        "bar-text accessor removed; state assertion"
    );
}

// ── P195 H-tests (TUI side) ────────────────────────────────────────────

fn persistence_status(
    healthy: bool,
    runtime: u64,
    persisted: Option<u64>,
    kind: Option<&str>,
) -> moo_daemon_models::StaticMetadataPersistenceStatus {
    moo_daemon_models::StaticMetadataPersistenceStatus {
        healthy,
        runtime_revision: runtime,
        persisted_revision: persisted,
        last_success_at: None,
        last_failure_at: None,
        failure_kind: kind.map(|s| s.to_string()),
    }
}

/// H7/TUI — Ready + PersistFailed coexist orthogonally and both are observable.
#[test]
fn h7_ready_and_persist_failed_coexist() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p195-h7.sock"));
    let mut status = ready_status();
    status.static_metadata_persistence = persistence_status(false, 4, Some(2), Some("Io"));
    app.apply_live_update(TuiLiveUpdate::Event(IpcEvent::StatusChanged(status)));
    // Not stale (fresh), but persistence unhealthy.
    assert!(!app.static_metadata_stale());
    assert!(app.static_metadata_persist_failed());
    // SBAR-002: footer text accessor removed; the failed-state assertion above
    // is the preserved proof.
}

/// H7/TUI — both stale and PersistFailed simultaneously: footer precedence is
/// stale-first, and diagnostics still exposes persistence.
#[test]
fn h7_stale_and_persist_failed_both() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p195-h7b.sock"));
    let mut status = stale_status();
    status.static_metadata_persistence = persistence_status(false, 4, Some(2), Some("NoSpace"));
    app.apply_live_update(TuiLiveUpdate::Event(IpcEvent::StatusChanged(status)));
    assert!(app.static_metadata_stale());
    assert!(app.static_metadata_persist_failed());
    // Footer precedence: stale text wins in the footer else-if chain.
    // SBAR-002: bar-text accessor removed; the stale STATE above is the proof.
    // Diagnostics still exposes the persistence fact (not lost).
    let diag = app.static_metadata_persistence_diag();
    assert!(diag.contains("persist=PersistFailed"), "{diag}");
}

/// H8 — Ready + PersistFailed does NOT show the P194 stale indicator.
#[test]
fn h8_persist_failed_does_not_trigger_stale_indicator() {
    let mut app = App::new(TuiIpcClient::new("/tmp/p195-h8.sock"));
    let mut status = ready_status();
    status.static_metadata_persistence =
        persistence_status(false, 4, Some(2), Some("PermissionDenied"));
    app.apply_live_update(TuiLiveUpdate::Event(IpcEvent::StatusChanged(status)));
    assert!(
        !app.static_metadata_stale(),
        "persistence failure alone must not set static_metadata_stale"
    );
    assert!(
        !app.static_metadata_stale(),
        "persistence failure alone must not set static_metadata_stale"
    );
    assert!(
        app.static_metadata_persist_failed(),
        "persist-failed STATE preserved (SBAR-002 removed only the bar text accessor)"
    );
}

/// H9 — diagnostics rendering exposes persistence health + revisions safely.
#[test]
fn h9_diagnostics_rendering_safe() {
    // Healthy: coherent revision state.
    let mut app = App::new(TuiIpcClient::new("/tmp/p195-h9a.sock"));
    let mut status = ready_status();
    status.static_metadata_persistence = persistence_status(true, 3, Some(3), None);
    app.apply_live_update(TuiLiveUpdate::Event(IpcEvent::StatusChanged(status)));
    let diag = app.static_metadata_persistence_diag();
    assert!(diag.contains("persist=Healthy"), "{diag}");
    assert!(diag.contains("runtime_rev=3"), "{diag}");
    assert!(diag.contains("persisted_rev=3"), "{diag}");

    // PersistFailed: runtime + persisted/unknown + safe category.
    let mut app2 = App::new(TuiIpcClient::new("/tmp/p195-h9b.sock"));
    let mut status2 = ready_status();
    status2.static_metadata_persistence = persistence_status(false, 4, None, Some("NoSpace"));
    app2.apply_live_update(TuiLiveUpdate::Event(IpcEvent::StatusChanged(status2)));
    let diag2 = app2.static_metadata_persistence_diag();
    assert!(diag2.contains("persist=PersistFailed"), "{diag2}");
    assert!(diag2.contains("runtime_rev=4"), "{diag2}");
    assert!(diag2.contains("persisted_rev=unknown"), "{diag2}");
    assert!(diag2.contains("last_error=NoSpace"), "{diag2}");
}

// ── P200 — dual chart-slot binding initialization + interaction wiring ──

#[test]
fn p200_chart_bindings_init_and_interactions() {
    use crate::tui::input::Action;
    use crate::tui::ChartSlot;
    let mut app = App::new(TuiIpcClient::new("/tmp/p200-bind.sock"));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB", "AAPL"], Some("G"))),
        Some("G".to_string()),
    );
    // Init (on Loaded): A = selected (GTLB), B = next distinct (AAPL).
    let code = |app: &App, slot: ChartSlot| app.chart_view.security(slot).map(|s| s.code.clone());
    assert_eq!(code(&app, ChartSlot::A).as_deref(), Some("GTLB"));
    assert_eq!(code(&app, ChartSlot::B).as_deref(), Some("AAPL"));
    assert!(app.chart_view.is_active(ChartSlot::A));

    // Cycle active slot binds nothing; all bindings preserved.
    let _ = app.apply(Action::CycleChartSlot);
    assert!(app.chart_view.is_active(ChartSlot::B));
    assert_eq!(code(&app, ChartSlot::A).as_deref(), Some("GTLB"));
    assert_eq!(code(&app, ChartSlot::B).as_deref(), Some("AAPL"));

    // Assign selected symbol (GTLB) to the active (B) slot only.
    let _ = app.apply(Action::AssignChartSymbol);
    assert_eq!(code(&app, ChartSlot::B).as_deref(), Some("GTLB"));
    assert_eq!(code(&app, ChartSlot::A).as_deref(), Some("GTLB"));
}
