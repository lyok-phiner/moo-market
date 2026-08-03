//! RS1m Phase 000O.10 — Live-Path Recovery and Full Test-Suite Closure.
//!
//! Closes the production recovery and the repository test baseline:
//! - the daemon subscription policy fix (000O.10) ensures watchlist/RS-tracked
//!   symbols hold the BasicQuote lease regardless of market-session state
//!   (covered behaviorally by daemon_tests Closed/Unknown cases);
//! - this target locks the runtime-side recovery and the refresh/reconnect
//!   preservation surface, plus the explicit "no market-open gating" guard.

use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{MarketDate, MinuteIndex, RS1mSampleStatus, SessionId, Symbol};

const TS_0: u64 = 1_704_205_800_000; // 2024-01-02 09:30 ET
const TS_1: u64 = 1_704_205_860_000; // 2024-01-02 09:31 ET

fn mk_ev(security: &str, price: &str, ts: u64) -> NormalizedMarketEvent {
    NormalizedMarketEvent {
        security: security.to_string(),
        sub_type: "BasicQuote".to_string(),
        timestamp_ms: ts,
        payload: NormalizedPayload::QuoteData {
            last_price: Some(price.to_string()),
            volume: Some(100),
            change_rate: None,
        },
    }
}

fn new_runtime() -> RSPipelineRuntime {
    let mut runtime = RSPipelineRuntime::new();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime.start_session(SessionId::new(MarketDate::new(2024, 1, 2)));
    runtime
}

fn aapl() -> Symbol {
    Symbol::parse_qualified("US.AAPL").unwrap()
}

#[test]
fn tracked_and_benchmark_events_reach_rs_runtime() {
    let mut runtime = new_runtime();
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", TS_0));
    assert!(runtime.health.benchmark_events_total > 0);
    assert!(runtime.health.tracked_events_total > 0);
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", TS_1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", TS_1));
    assert!(
        runtime.health.samples_valid_total > 0,
        "completed minute computed"
    );
    let bench = Symbol::parse_qualified("US.QQQ").unwrap();
    assert_eq!(
        runtime.pair_state(&aapl(), &bench, MinuteIndex::try_new(0).unwrap()),
        Some(moo::app::runtime::engine::PairState::Computed)
    );
}

#[test]
fn first_valid_rs_sample_visible_after_subscription_recovery() {
    let mut runtime = new_runtime();
    // Tracked starvation first (as if the BasicQuote lease were missing)…
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", TS_1));
    assert!(runtime.snapshot(&aapl()).is_none());

    // …then the lease/subscription recovers and tracked events flow.
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", TS_1));
    let snap = runtime
        .snapshot(&aapl())
        .expect("sample visible after recovery");
    assert_eq!(snap.valid_count, 1);
    assert_eq!(
        snap.sample_at(MinuteIndex::try_new(0).unwrap())
            .unwrap()
            .status,
        RS1mSampleStatus::Valid
    );
    assert!(snap.latest_valid.is_some());
}

#[test]
fn no_market_open_gating_in_subscription_planning() {
    // The daemon subscription loops (startup + runtime refresh) must no longer
    // contain the market-open-only SkipAutoSubscribe gate for candidates.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in [
        "crates/moo-daemon-core/src/daemon/service_startup.rs",
        "crates/moo-daemon-core/src/daemon/service_refresh.rs",
    ] {
        let src = std::fs::read_to_string(root.join(file)).unwrap();
        let prod = src.split("#[cfg(test)]").next().unwrap_or(&src);
        assert!(
            !prod.contains("SkipAutoSubscribe"),
            "{file} must not skip candidate BasicQuote by market state"
        );
        assert!(
            prod.contains("restore_global_subscriptions") && prod.contains("add_feed_owner"),
            "{file} must grant the BasicQuote lease unconditionally"
        );
    }
}

#[test]
fn refresh_and_reconnect_paths_preserve_basicquote() {
    // The runtime has no market-state concept: events received before/after a
    // reconnect produce samples identically once both sides flow. The daemon
    // lease survives reconnect (feed_owners persist; restore re-subscribes
    // OpenD) — covered at the daemon level; here we lock the runtime side.
    let mut runtime = new_runtime();
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", TS_1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", TS_1));
    assert_eq!(runtime.snapshot(&aapl()).unwrap().valid_count, 1);

    // Reset (flush + clear), re-register, reconnect to a new session: the
    // subscription recovery must resume updates.
    runtime.reset();
    runtime
        .add_tracked_symbol(aapl(), Symbol::parse_qualified("US.QQQ").unwrap())
        .unwrap();
    runtime.start_session(SessionId::new(MarketDate::new(2024, 1, 2)));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", TS_0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", TS_1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", TS_1));
    assert_eq!(
        runtime.snapshot(&aapl()).unwrap().valid_count,
        1,
        "updates resume after reconnect"
    );
}
