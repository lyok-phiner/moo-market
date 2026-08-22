//! 000R.11 — RS1m Product-only shadow engine contracts.

use std::sync::{Mutex, MutexGuard};

use moo::app::runtime::RSPipelineRuntime;
use moo_domain::{MarketDate, MinuteIndex, OneMinuteBar, SessionId, Symbol};

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct Gates {
    _lock: MutexGuard<'static, ()>,
}
impl Gates {
    fn all() -> Self {
        let lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        unsafe {
            std::env::set_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN", "1");
            std::env::set_var("MOO_RS1M_PRODUCT_SHADOW", "1");
        }
        Self { _lock: lock }
    }
    fn shadow_without_products() -> Self {
        let lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        unsafe {
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN");
            std::env::set_var("MOO_RS1M_PRODUCT_SHADOW", "1");
        }
        Self { _lock: lock }
    }
}
impl Drop for Gates {
    fn drop(&mut self) {
        unsafe {
            std::env::remove_var("MOO_CANONICAL_MINUTEBAR_DUAL_RUN");
            std::env::remove_var("MOO_RS1M_PRODUCT_SHADOW");
        }
    }
}

fn session(day: u8) -> SessionId {
    SessionId::new(MarketDate::new(2024, 8, day))
}
fn symbol(value: &str) -> Symbol {
    Symbol::parse_qualified(value).unwrap()
}
fn bar(day: u8, code: &str, open: f64, close: f64) -> OneMinuteBar {
    let sid = session(day);
    OneMinuteBar::try_new(
        symbol(code),
        sid.timestamp_for_index(MinuteIndex::try_new(0).unwrap()),
        format!("2024-08-{day:02}"),
        open,
        open.max(close),
        open.min(close),
        close,
        10,
    )
    .unwrap()
}
fn configured(day: u8) -> RSPipelineRuntime {
    let mut runtime = RSPipelineRuntime::new();
    runtime.start_session(session(day));
    runtime
        .add_tracked_symbol(symbol("US.AAPL"), symbol("US.QQQ"))
        .unwrap();
    runtime
}

#[test]
fn product_only_shadow_matches_authoritative_legacy_rs1m() {
    let _gates = Gates::all();
    let mut runtime = configured(1);
    runtime.ingest_bar_to_session_cache(bar(1, "US.AAPL", 100.0, 101.0));
    let legacy = runtime
        .ingest_bar_to_session_cache(bar(1, "US.QQQ", 200.0, 201.0))
        .unwrap()
        .1
        .unwrap();
    assert!(legacy.value.is_some());
    eprintln!(
        "DBG env shadow={:?} dual={:?} metrics={:?}",
        std::env::var_os("MOO_RS1M_PRODUCT_SHADOW"),
        std::env::var_os("MOO_CANONICAL_MINUTEBAR_DUAL_RUN"),
        runtime.rs1m_product_shadow_metrics()
    );
    let metrics = runtime.rs1m_product_shadow_metrics();
    assert_eq!(metrics.attempts, 1);
    assert_eq!(metrics.outputs, 1);
    assert_eq!(metrics.equivalent, 1);
    assert_eq!(metrics.mismatches, 0);
    assert_eq!(metrics.fallbacks, 0);
    assert_eq!(metrics.output_cache_entries, 1);
}

#[test]
fn missing_canonical_product_falls_back_without_changing_legacy_rs1m() {
    let _gates = Gates::shadow_without_products();
    let mut runtime = configured(1);
    runtime.ingest_bar_to_session_cache(bar(1, "US.AAPL", 100.0, 101.0));
    let legacy = runtime
        .ingest_bar_to_session_cache(bar(1, "US.QQQ", 200.0, 201.0))
        .unwrap()
        .1
        .unwrap();
    assert!(legacy.value.is_some());
    let metrics = runtime.rs1m_product_shadow_metrics();
    assert_eq!(metrics.attempts, 1);
    assert_eq!(metrics.input_misses, 1);
    assert_eq!(metrics.fallbacks, 1);
    assert_eq!(metrics.outputs, 0);
}

#[test]
fn correction_reconnect_and_rollover_keep_shadow_outputs_equivalent_and_isolated() {
    let _gates = Gates::all();
    let mut runtime = configured(1);
    runtime.ingest_bar_to_session_cache(bar(1, "US.AAPL", 100.0, 101.0));
    runtime.ingest_bar_to_session_cache(bar(1, "US.QQQ", 200.0, 201.0));
    // Explicit correction must generate another Product-only shadow output.
    runtime.ingest_bar_to_session_cache(bar(1, "US.AAPL", 100.0, 102.0));
    // Identical reconnect hydration does not recompute legacy or shadow output.
    runtime.ingest_bar_to_session_cache(bar(1, "US.AAPL", 100.0, 102.0));
    let before = runtime.rs1m_product_shadow_metrics();
    assert_eq!(before.equivalent, 2);
    runtime.start_session(session(2));
    runtime.ingest_bar_to_session_cache(bar(2, "US.AAPL", 100.0, 101.0));
    runtime.ingest_bar_to_session_cache(bar(2, "US.QQQ", 200.0, 201.0));
    let after = runtime.rs1m_product_shadow_metrics();
    assert_eq!(after.equivalent, 3);
    assert_eq!(after.mismatches, 0);
    assert!(after.output_cache_entries >= 2);
}
