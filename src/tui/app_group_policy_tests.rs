//! 000P.5 — Watchlist CUSTOM-only group contract (failing first).
//!
//! The active group must always be a CUSTOM group:
//! - startup/reload/reconnect preserve the custom group;
//! - the system "All" group (any casing) is never a valid active group;
//! - a missing custom group is an explicit error, never a silent ALL fallback;
//! - the visible symbol count matches the custom group's membership.

use super::app_test_fixtures::membership_result;
use super::{sanitize_watchlist_group, App, ScreenState};
use crate::tui::ipc::TuiIpcClient;
use crate::tui::preferences::TuiUiPreferences;

fn app() -> App {
    App::new(TuiIpcClient::new("/tmp/test.sock"))
}

fn prefs(group: Option<&str>) -> TuiUiPreferences {
    TuiUiPreferences {
        last_group: group.map(str::to_string),
        ..Default::default()
    }
}

#[test]
fn startup_loads_custom_group_only() {
    let mut app = app();
    app.apply_preferences(&prefs(Some("RustTest")), None);
    assert_eq!(app.current_group(), Some("RustTest"));
    app.apply_membership_result(
        Ok(membership_result(&["GTLB", "HOOD"], Some("RustTest"))),
        Some("RustTest".to_string()),
    );
    let model = app.current_model().expect("loaded");
    assert_eq!(model.rows.len(), 2);
    assert_eq!(app.current_group(), Some("RustTest"));
}

#[test]
fn all_group_is_never_implicit_fallback() {
    for forbidden in ["All", "ALL", "all", "全部"] {
        let mut app = app();
        app.apply_preferences(&prefs(Some(forbidden)), None);
        assert_eq!(
            app.current_group(),
            None,
            "{forbidden:?} must never become the active group"
        );
    }
    // The CLI override path is sanitized the same way.
    let mut app = app();
    app.apply_preferences(&prefs(None), Some(Some("ALL".to_string())));
    assert_eq!(app.current_group(), None);
}

#[test]
fn sanitize_keeps_custom_group_names() {
    assert_eq!(
        sanitize_watchlist_group(Some("RustTest".to_string())),
        Some("RustTest".to_string())
    );
    assert_eq!(
        sanitize_watchlist_group(Some(" ETF ".to_string())),
        Some(" ETF ".to_string())
    );
    assert_eq!(sanitize_watchlist_group(None), None);
}

#[test]
fn reload_preserves_custom_group() {
    let mut app = app();
    app.apply_preferences(&prefs(Some("RustTest")), None);
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("RustTest"))),
        Some("RustTest".to_string()),
    );
    app.reload();
    assert_eq!(
        app.current_group(),
        Some("RustTest"),
        "reload must preserve the custom group"
    );
}

#[test]
fn unchanged_membership_does_not_restart_live_session() {
    let mut app = app();
    app.apply_preferences(&prefs(Some("RustTest")), None);
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("RustTest"))),
        Some("RustTest".to_string()),
    );
    let generation = app.live_session_generation;
    let snapshot = crate::tui::watchlist_membership::build_snapshot(
        1,
        crate::WatchlistGroupName::new("RustTest").unwrap(),
        vec![crate::Security::new(crate::Market::Us, "GTLB")],
        std::time::Instant::now(),
        1,
        1,
    )
    .unwrap();
    app.replace_watchlist_from_membership(&snapshot);
    assert_eq!(app.live_session_generation, generation);
}

#[test]
fn reconnect_preserves_custom_group() {
    let mut app = app();
    app.apply_preferences(&prefs(Some("RustTest")), None);
    app.apply_membership_result(
        Ok(membership_result(&["GTLB"], Some("RustTest"))),
        Some("RustTest".to_string()),
    );
    app.membership_reconnect();
    assert_eq!(
        app.current_group(),
        Some("RustTest"),
        "reconnect must preserve the custom group"
    );
}

#[test]
fn missing_custom_group_is_explicit_error() {
    let mut app = app();
    app.apply_preferences(&prefs(Some("RustTest")), None);
    app.apply_membership_result(
        Err("Watchlist group not found: Missing".to_string()),
        Some("Missing".to_string()),
    );
    assert!(
        matches!(app.state, ScreenState::Error { .. }),
        "a missing custom group must be an explicit error, never a silent ALL fallback"
    );
    assert_ne!(
        app.current_group(),
        Some("All"),
        "the active group must never become the system All group"
    );
}

#[test]
fn visible_symbol_count_matches_custom_group() {
    let mut app = app();
    app.apply_preferences(&prefs(Some("RustTest")), None);
    app.apply_membership_result(
        Ok(membership_result(
            &["GTLB", "HOOD", "NOW"],
            Some("RustTest"),
        )),
        Some("RustTest".to_string()),
    );
    let model = app.current_model().expect("loaded");
    assert_eq!(model.rows.len(), 3);
    assert_eq!(app.active_custom_group_members.len(), 3);
    assert!(app.active_custom_group_members.iter().all(|symbol| {
        let label = crate::api::helpers::format_symbol(symbol);
        label == "US.GTLB" || label == "US.HOOD" || label == "US.NOW"
    }));
}

#[test]
fn idle_event_loop_blocks_without_work() {
    use std::time::Duration;
    let app = app();
    // The main loop polls with a real timeout when idle (no spin), so an idle
    // after-hours session does not busy-loop a core.
    let timeout = app.main_poll_timeout_at(std::time::Instant::now());
    assert!(
        timeout >= Duration::from_millis(100),
        "idle poll must block for at least 100ms, got {timeout:?}"
    );
}
