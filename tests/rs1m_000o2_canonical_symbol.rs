//! RS1m Phase 000O.2 — Canonical Symbol Identity and Benchmark Wiring.
//!
//! Locks the canonical-identity invariant across registration, events, cache,
//! RSStore, and chart lookup, and covers benchmark subscription verification.
//!
//! The production-path test `market_qualified_live_path_produces_valid_rs1m`
//! was authored first against the pre-change implementation (bare `QQQ`
//! benchmark registration) and FAILED with no sample stored at all. After the
//! Phase 000O.2 fix the registration mirrors the production default
//! (`US.QQQ`) and the same test passes end-to-end.

use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{
    MarketDate, MinuteIndex, RS1mSampleStatus, SessionCache, SessionId, Symbol, UtcMillis,
};

const MIN0: u64 = 1_704_205_800_000; // 2024-01-02 09:30 ET
const MIN1: u64 = 1_704_205_860_000; // 2024-01-02 09:31 ET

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
    runtime.start_session(SessionId::new(MarketDate::new(2024, 1, 2)));
    runtime
}

/// Mirrors the production registration in `App::init_rs_pipeline` after the
/// Phase 000O.2 fix: tracked and benchmark are both canonical US symbols.
fn register_production_style(runtime: &mut RSPipelineRuntime) {
    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let benchmark = Symbol::parse_qualified("US.QQQ").unwrap();
    runtime.add_tracked_symbol(tracked, benchmark).unwrap();
}

// ──────────────────────────────────────────────
// 6.1 Canonical symbol contract
// ──────────────────────────────────────────────

#[test]
fn canonical_us_symbol_roundtrip() {
    let sym = Symbol::parse_qualified("US.AAPL").unwrap();
    assert_eq!(sym.as_str(), "US.AAPL");
    assert!(sym.is_qualified());
    assert_eq!(Symbol::parse_qualified(sym.as_str()).unwrap(), sym);
    // Application conversion path is stable too.
    let security = moo::Security::new(moo::Market::Us, "AAPL");
    let converted = moo::api::helpers::canonical_symbol(&security).unwrap();
    assert_eq!(converted, sym);
}

#[test]
fn canonical_symbol_normalizes_case() {
    assert_eq!(
        Symbol::parse_qualified(" us.aapl ").unwrap().as_str(),
        "US.AAPL"
    );
    assert_eq!(
        Symbol::parse_qualified("Us.Aapl").unwrap().as_str(),
        "US.AAPL"
    );
    assert_eq!(
        Symbol::parse_qualified("US.QQQ").unwrap().as_str(),
        "US.QQQ"
    );
}

#[test]
fn canonical_symbol_preserves_numeric_code() {
    assert_eq!(
        Symbol::parse_qualified("HK.00700").unwrap().as_str(),
        "HK.00700"
    );
    assert_eq!(
        Symbol::parse_qualified("US.123").unwrap().as_str(),
        "US.123"
    );
}

#[test]
fn canonical_symbol_rejects_empty_market() {
    assert!(Symbol::parse_qualified("AAPL").is_err());
    assert!(Symbol::parse_qualified(".AAPL").is_err());
    assert!(Symbol::parse_qualified("").is_err());
}

#[test]
fn canonical_symbol_rejects_empty_code() {
    assert!(Symbol::parse_qualified("US.").is_err());
    assert!(Symbol::parse_qualified("US").is_err());
}

#[test]
fn canonical_symbol_rejects_malformed_input() {
    assert!(Symbol::parse_qualified("US.AAPL.X").is_err());
    assert!(Symbol::parse_qualified("US.A B").is_err());
    assert!(Symbol::parse_qualified("123.AAPL").is_err());
    assert!(Symbol::parse_qualified("US.QQQ.").is_err()); // trailing empty code
}

#[test]
fn bare_symbol_requires_explicit_market_context() {
    // Permissive constructor still exists for low-level/data-layer use…
    let bare = Symbol::parse("QQQ").unwrap();
    assert!(!bare.is_qualified());
    // …but it never enters the production boundary without market context.
    assert!(Symbol::parse_qualified("QQQ").is_err());
    let security = moo::Security::new(moo::Market::Us, "QQQ");
    assert_eq!(
        moo::api::helpers::canonical_symbol(&security)
            .unwrap()
            .as_str(),
        "US.QQQ"
    );
}

#[test]
fn bare_symbol_cannot_enter_runtime() {
    let mut runtime = new_runtime();
    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    assert!(matches!(
        runtime.add_tracked_symbol(tracked.clone(), Symbol::parse("QQQ").unwrap()),
        Err(moo_domain::DomainError::SymbolNotCanonical { .. })
    ));
    assert!(matches!(
        runtime.add_tracked_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap()
        ),
        Err(moo_domain::DomainError::SymbolNotCanonical { .. })
    ));
    assert!(runtime
        .add_tracked_symbol(tracked, Symbol::parse_qualified("US.QQQ").unwrap())
        .is_ok());
}

// ──────────────────────────────────────────────
// 6.2 Production-path defect test (failing-first)
// ──────────────────────────────────────────────

#[test]
fn market_qualified_live_path_produces_valid_rs1m() {
    let mut runtime = new_runtime();
    register_production_style(&mut runtime);

    // Two same-minute ticks per symbol (minute 0), then minute-1 ticks that
    // roll both completed bars over (benchmark first, then tracked).
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));

    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let series = runtime
        .rs_series(&tracked)
        .expect("AAPL series must exist after completion");
    assert_eq!(
        series.len_present(),
        1,
        "one final sample per completed minute"
    );

    let (idx, sample) = series.iter_present().next().unwrap();
    assert_eq!(idx.value(), 0);
    assert_eq!(sample.status, RS1mSampleStatus::Valid);
    assert_eq!(
        sample.benchmark.as_str(),
        "US.QQQ",
        "sample benchmark identity must be the canonical registered benchmark"
    );
    // cumulative_session_v2: anchored cumulative index; minute 0 is the
    // anchor minute → exactly 1.0 (parity).
    let expected = 1.0;
    assert!((sample.value.unwrap().as_decimal() - expected).abs() < 1e-9);
    assert_eq!(runtime.health.samples_valid_total, 1);
    assert_eq!(runtime.health.symbol_normalization_failures_total, 0);
}

// ──────────────────────────────────────────────
// 6.3 Exact benchmark detection
// ──────────────────────────────────────────────

#[test]
fn registered_benchmark_event_is_classified() {
    let mut runtime = new_runtime();
    register_production_style(&mut runtime);
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    assert_eq!(runtime.health.qqq_events_total, 1);
}

#[test]
fn benchmark_detection_uses_exact_identity() {
    let mut runtime = new_runtime();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.QQQX").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    // Two tracked events (including one whose code contains "QQQ") + one real
    // benchmark event. Only the exact registered benchmark is classified.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQX", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQX", "150.50", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    assert_eq!(
        runtime.health.qqq_events_total, 1,
        "only the exact registered benchmark event is classified"
    );
}

#[test]
fn non_benchmark_symbol_containing_qqq_is_not_misclassified() {
    let mut runtime = new_runtime();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.QQQ5").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ5", "150.00", MIN0));
    assert_eq!(runtime.health.qqq_events_total, 0);
    assert_eq!(runtime.health.events_by_symbol.get("US.QQQ5"), Some(&1));
}

// ──────────────────────────────────────────────
// 6.4 Registration and lookup identity
// ──────────────────────────────────────────────

#[test]
fn tracked_and_benchmark_registration_are_canonical() {
    let mut runtime = new_runtime();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.MSFT").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    let required = runtime.required_benchmark_symbols();
    assert_eq!(
        required,
        vec![Symbol::parse_qualified("US.QQQ").unwrap()],
        "benchmark set is unique and canonical"
    );
    assert_eq!(runtime.health.benchmark_symbols, vec!["US.QQQ".to_string()]);
    assert_eq!(runtime.health.tracked_symbol_count, 2);
}

#[test]
fn session_cache_insert_and_lookup_use_same_symbol() {
    let sid = SessionId::new(MarketDate::new(2024, 1, 2));
    let mut cache = SessionCache::new(sid);
    let m0 = MinuteIndex::try_new(0).unwrap();
    let qualified = Symbol::parse_qualified("US.QQQ").unwrap();
    let bar = moo_domain::OneMinuteBar::try_new(
        qualified.clone(),
        UtcMillis::from_unix_millis(MIN0 as i64),
        "2024-01-02",
        200.0,
        201.0,
        199.0,
        200.5,
        1,
    )
    .unwrap();
    cache.insert_bar(bar).unwrap();
    assert!(cache.bar(&qualified, m0).is_some());
    assert!(cache.bar(&Symbol::parse("QQQ").unwrap(), m0).is_none());
}

#[test]
fn rs_store_insert_and_query_use_same_symbol() {
    use moo::rs_store::RSStore;
    let mut store = RSStore::new();
    let tracked = Symbol::parse_qualified("US.AAPL").unwrap();
    let benchmark = Symbol::parse_qualified("US.QQQ").unwrap();
    let m0 = MinuteIndex::try_new(0).unwrap();
    store.insert_sample(
        tracked.clone(),
        m0,
        moo_domain::RS1mSample {
            symbol: tracked.clone(),
            benchmark,
            minute_ts: UtcMillis::from_unix_millis(MIN0 as i64),
            value: Some(moo_domain::Rs1mValue::try_new(0.001).unwrap()),
            symbol_return: Some(0.006),
            benchmark_return: Some(0.005),
            status: RS1mSampleStatus::Valid,
            quality: Default::default(),
        },
    );
    assert!(store.get_sample(&tracked, m0).is_some());
    assert!(store
        .get_sample(&Symbol::parse("AAPL").unwrap(), m0)
        .is_none());
}

#[test]
fn chart_series_lookup_uses_registered_symbol_identity() {
    let mut runtime = new_runtime();
    register_production_style(&mut runtime);
    // Build a completed minute so the store has a series under the canonical key.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN1));

    let canonical = Symbol::parse_qualified("US.AAPL").unwrap();
    // The renderer resolves the row security through the same canonical path.
    let row_security = moo::Security::new(moo::Market::Us, "AAPL");
    let resolved = moo::api::helpers::canonical_symbol(&row_security).unwrap();
    assert_eq!(resolved, canonical);
    assert!(runtime.rs_series(&resolved).is_some());
    // A bare code cannot reach the store.
    assert!(runtime.rs_series(&Symbol::parse("AAPL").unwrap()).is_none());
}

// ──────────────────────────────────────────────
// 6.5 Benchmark subscription verification
// ──────────────────────────────────────────────

#[test]
fn required_benchmark_is_in_subscription_plan() {
    let mut runtime = new_runtime();
    register_production_style(&mut runtime);
    let required = runtime.required_benchmark_symbols();
    assert_eq!(required, vec![Symbol::parse_qualified("US.QQQ").unwrap()]);
    let subscribed = vec![moo::Security::new(moo::Market::Us, "QQQ")];
    assert!(moo::api::helpers::missing_benchmark_securities(&required, &subscribed).is_empty());
}

#[test]
fn required_benchmark_is_not_duplicated() {
    let mut runtime = new_runtime();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime
        .add_tracked_symbol(
            Symbol::parse_qualified("US.MSFT").unwrap(),
            Symbol::parse_qualified("US.QQQ").unwrap(),
        )
        .unwrap();
    let required = runtime.required_benchmark_symbols();
    assert_eq!(required.len(), 1);
    let subscribed = vec![
        moo::Security::new(moo::Market::Us, "QQQ"),
        moo::Security::new(moo::Market::Us, "QQQ"),
    ];
    assert!(moo::api::helpers::missing_benchmark_securities(&required, &subscribed).is_empty());
}

#[test]
fn missing_benchmark_subscription_is_explicit() {
    let required = vec![Symbol::parse_qualified("US.QQQ").unwrap()];
    // No feed at all → the requirement is surfaced, never silently absorbed.
    assert_eq!(
        moo::api::helpers::missing_benchmark_securities(&required, &[]),
        required
    );
    // Wrong symbols subscribed → still explicit.
    let subscribed = vec![moo::Security::new(moo::Market::Us, "SPY")];
    assert_eq!(
        moo::api::helpers::missing_benchmark_securities(&required, &subscribed),
        required
    );
    // Correct subscription → empty.
    let subscribed = vec![moo::Security::new(moo::Market::Us, "QQQ")];
    assert!(moo::api::helpers::missing_benchmark_securities(&required, &subscribed).is_empty());
}
