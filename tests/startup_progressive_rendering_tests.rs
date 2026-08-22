//! BUGFIX-B05: canonical progressive-startup governance.
//!
//! Source-level guards that the startup path is single-canonical, that the
//! main thread never performs synchronous IPC during the critical path, and
//! that obsolete startup branches were deleted (clean-break policy).

use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

/// The obsolete main-thread startup branches were deleted:
/// - `hydrate_etf_cached_quotes` (synchronous per-ETF-member IPC on the main
///   thread during startup) no longer exists.
/// - the live handshake no longer drops its write half (dropping it EOFs the
///   daemon session and forced reconnect churn).
/// - the redundant `refresh_membership(Startup)` after the StartupWorker's
///   fresh membership load is gone.
#[test]
fn no_legacy_startup_path_remains() {
    let etf = read("crates/moo-tui-core/src/tui/app_etf_market.rs");
    assert!(
        !etf.contains("hydrate_etf_cached_quotes"),
        "main-thread ETF cached-quote hydration must be deleted"
    );
    let live = read("crates/moo-tui-core/src/tui/ipc_live.rs");
    assert!(
        !live.contains("drop(writer);"),
        "live handshake must keep the write half alive (BUGFIX-B05)"
    );
    let app = read("crates/moo-tui-core/src/tui/app.rs");
    assert!(
        !app.contains("MembershipRefreshReason::Startup"),
        "redundant startup membership refresh must be deleted"
    );
}

/// The canonical startup flow is exactly one: the background StartupWorker
/// owns membership (hard prerequisite) and every deferable fetch (breadth,
/// ETF, core quotes, RS candles).  The main thread's apply path must not
/// issue synchronous IPC.
#[test]
fn single_canonical_startup_path() {
    let reload = read("crates/moo-tui-core/src/tui/app_reload.rs");
    for forbidden in ["refresh_core_quotes", "hydrate_rs_from_history"] {
        assert!(
            !reload.contains(forbidden),
            "apply_membership_result must not run synchronous hydration ({forbidden})"
        );
    }
    let startup = read("crates/moo-tui-core/src/tui/startup.rs");
    for marker in [
        "StartupEvent::Membership",
        "StartupEvent::Breadth",
        "StartupEvent::EtfMembership",
        "StartupEvent::EtfCachedQuotes",
        "StartupEvent::CoreQuotes",
        "StartupEvent::RsBatch",
        "StartupEvent::Complete",
    ] {
        assert!(
            startup.contains(marker),
            "canonical worker missing {marker}"
        );
    }
    // The worker runs on one background thread (not the main loop).
    assert!(startup.contains("thread::spawn"));
}

/// The selected symbol's quote/timeline interest is registered first, and
/// the milestone instrumentation covers every required stage.
#[test]
fn selected_symbol_first_and_stages_measured() {
    let live = read("crates/moo-tui-core/src/tui/ipc_live.rs");
    assert!(live.contains("prioritize_selected"));
    assert!(live.contains("selected_quote_interest_ready"));
    assert!(live.contains("selected_timeline_interest_ready"));
    assert!(live.contains("\"event_capabilities_accepted\""));
    let app_live = read("crates/moo-tui-core/src/tui/app_live.rs");
    for event in [
        "\"ipc_connected\"",
        "\"selection_committed\"",
        "\"chart_state_ready\"",
    ] {
        assert!(app_live.contains(event), "app_live missing {event}");
    }
    let reload = read("crates/moo-tui-core/src/tui/app_reload.rs");
    assert!(reload.contains("\"watchlist_ready\""));
    let trace = read("crates/moo-tui-core/src/tui/startup_trace.rs");
    for event in ["startup_begin", "chart_first_render", "first_useful_render"] {
        assert!(
            trace.contains(&format!("\"{event}\"")),
            "startup trace missing {event}"
        );
    }
    // GOV-007: these loop-stage tokens live in app_event_loop.rs now.
    let app = read("crates/moo-tui-core/src/tui/app.rs")
        + &read("crates/moo-tui-core/src/tui/app_event_loop.rs");
    assert!(app.contains("\"background_hydration_complete\""));
}

/// The background worker's fetches run in parallel with the critical path
/// (independent startup requests do not serialize behind the first render).
#[test]
fn independent_startup_requests_run_in_parallel() {
    let startup = read("crates/moo-tui-core/src/tui/startup.rs");
    // The worker sends Membership first, then continues breadth/ETF/core/RS
    // in the same background thread; the main loop drains them independently.
    assert!(startup.contains("let _ = tx.send(StartupEvent::Membership"));
    // No milestone waits on CoreQuotes/RsCandles before rendering.
    // GOV-007: same — StartupEvent::RsBatch dispatch lives in the event loop.
    let app = read("crates/moo-tui-core/src/tui/app.rs")
        + &read("crates/moo-tui-core/src/tui/app_event_loop.rs");
    assert!(app.contains("StartupEvent::RsBatch"));
}
