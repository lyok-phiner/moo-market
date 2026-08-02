//! 000R.10 — Canonical MinuteBar Product dual-run contracts.

use moo::app::runtime::RSPipelineRuntime;
use std::sync::{Mutex, MutexGuard};

use moo_domain::{MarketDate, MinuteIndex, OneMinuteBar, SessionId, Symbol};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn session(day: u8) -> SessionId {
    SessionId::new(MarketDate::new(2024, 8, day))
}
fn bar(day: u8, close: f64) -> OneMinuteBar {
    let sid = session(day);
    OneMinuteBar::try_new(
        Symbol::parse_qualified("US.AAPL").unwrap(),
        sid.timestamp_for_index(MinuteIndex::try_new(0).unwrap()),
        format!("2024-08-{day:02}"),
        100.0,
        close.max(101.0),
        99.0,
        close,
        10,
    )
    .unwrap()
}

struct Gates {
    _lock: MutexGuard<'static, ()>,
}
impl Gates {
    fn dual_run_only() -> Self {
        let lock = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN", "1");
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_SHADOW_READ");
            std::env::set_var("MOO_CANONICAL_MINUTEBAR_READ_OWNER_PILOT", "1");
        }
        Self { _lock: lock }
    }

    fn enabled() -> Self {
        let lock = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN", "1");
            std::env::set_var("MOO_CANONICAL_MINUTEBAR_SHADOW_READ", "1");
            std::env::set_var("MOO_CANONICAL_MINUTEBAR_READ_OWNER_PILOT", "1");
        }
        Self { _lock: lock }
    }

    fn disabled() -> Self {
        let lock = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN");
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_SHADOW_READ");
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_READ_OWNER_PILOT");
        }
        Self { _lock: lock }
    }
}
impl Drop for Gates {
    fn drop(&mut self) {
        unsafe {
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN");
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_SHADOW_READ");
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_READ_OWNER_PILOT");
        }
    }
}

#[test]
fn exact_minutebar_product_is_shadow_equivalent_and_owner_hit_without_changing_legacy_ingestion() {
    let _gates = Gates::enabled();
    let mut runtime = RSPipelineRuntime::new();
    runtime.start_session(session(1));
    let legacy = bar(1, 100.5);
    let result = runtime.ingest_bar_to_session_cache(legacy).unwrap().0;
    assert_eq!(result.bar_insert, moo_domain::InsertOutcome::Inserted);
    let metrics = runtime.minutebar_product_metrics();
    assert_eq!(metrics.mirror_applied, 1);
    assert_eq!(metrics.shadow_equivalent, 1);
    assert_eq!(metrics.read_owner_hits, 1);
    assert_eq!(metrics.read_owner_fallbacks, 0);
}

#[test]
fn correction_replaces_legacy_bar_and_product_revision_stays_equivalent() {
    let _gates = Gates::enabled();
    let mut runtime = RSPipelineRuntime::new();
    runtime.start_session(session(1));
    runtime.ingest_bar_to_session_cache(bar(1, 100.5)).unwrap();
    let corrected = runtime
        .ingest_bar_to_session_cache(bar(1, 100.7))
        .unwrap()
        .0;
    assert_eq!(corrected.bar_insert, moo_domain::InsertOutcome::Replaced);
    let metrics = runtime.minutebar_product_metrics();
    assert_eq!(metrics.read_owner_hits, 2);
    assert_eq!(metrics.shadow_mismatches, 0);
}

#[test]
fn reconnect_rehydrate_is_idempotent_for_identical_legacy_minutebar() {
    let _gates = Gates::enabled();
    let mut runtime = RSPipelineRuntime::new();
    runtime.start_session(session(1));
    runtime.ingest_bar_to_session_cache(bar(1, 100.5)).unwrap();
    let same = runtime
        .ingest_bar_to_session_cache(bar(1, 100.5))
        .unwrap()
        .0;
    assert_eq!(same.bar_insert, moo_domain::InsertOutcome::Unchanged);
    let metrics = runtime.minutebar_product_metrics();
    assert_eq!(metrics.read_owner_hits, 1);
    assert_eq!(metrics.cache_current_entries, 1);
}

#[test]
fn session_rollover_promotes_only_previous_date_and_new_session_remains_independent() {
    let _gates = Gates::enabled();
    let mut runtime = RSPipelineRuntime::new();
    runtime.start_session(session(1));
    runtime.ingest_bar_to_session_cache(bar(1, 100.5)).unwrap();
    runtime.start_session(session(2));
    runtime.ingest_bar_to_session_cache(bar(2, 101.5)).unwrap();
    let metrics = runtime.minutebar_product_metrics();
    // current day write + latest-completed promotion + current day-2 write
    assert!(metrics.mirror_applied >= 3);
    assert_eq!(metrics.read_owner_hits, 2);
}

#[test]
fn owner_pilot_without_mirror_automatically_falls_back_to_legacy() {
    let _gates = Gates::dual_run_only();
    unsafe {
        std::env::remove_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN");
    }
    let mut runtime = RSPipelineRuntime::new();
    runtime.start_session(session(1));
    assert!(runtime.ingest_bar_to_session_cache(bar(1, 100.5)).is_some());
    let metrics = runtime.minutebar_product_metrics();
    assert_eq!(metrics.read_owner_attempts, 1);
    assert_eq!(metrics.read_owner_hits, 0);
    assert_eq!(metrics.read_owner_fallbacks, 1);
}

#[test]
fn gates_disabled_preserve_legacy_only_session_cache_path() {
    let _gates = Gates::disabled();
    let mut runtime = RSPipelineRuntime::new();
    runtime.start_session(session(1));
    assert!(runtime.ingest_bar_to_session_cache(bar(1, 100.5)).is_some());
    assert_eq!(runtime.minutebar_product_metrics().mirror_applied, 0);
}
