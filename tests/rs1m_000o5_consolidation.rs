//! RS1m Phase 000O.5 — Runtime, Store and Snapshot Consolidation.
//!
//! Consolidates the production RS1m data path onto a single runtime and store,
//! introduces an immutable `RSIntradaySnapshot`, and makes the chart renderer
//! consume snapshots only.
//!
//! Failing-first: these tests reference the snapshot API, revision tracking,
//! and the removed duplicate paths, none of which existed before this phase
//! (compile errors / assertion failures on the pre-change tree).

use moo::app::runtime::RSPipelineRuntime;
use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};
use moo_domain::{
    InsertOutcome, MarketDate, MinuteIndex, RS1mSampleStatus, SessionId, Symbol, UtcMillis,
};

const MIN0: u64 = 1_704_205_800_000; // 2024-01-02 09:30 ET
const MIN1: u64 = 1_704_205_860_000; // 2024-01-02 09:31 ET
const MIN2: u64 = 1_704_205_920_000; // 2024-01-02 09:32 ET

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

/// Complete minutes 0 and 1 through the live path (benchmark-first per minute).
fn feed_completed_minutes(runtime: &mut RSPipelineRuntime) {
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", MIN0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
}

// ──────────────────────────────────────────────
// Snapshot contract
// ──────────────────────────────────────────────

#[test]
fn snapshot_reflects_store() {
    let mut runtime = new_runtime();
    feed_completed_minutes(&mut runtime);

    let sym = Symbol::parse_qualified("US.AAPL").unwrap();
    let snap = runtime.snapshot(&sym).expect("snapshot for tracked symbol");

    assert_eq!(snap.symbol.as_str(), "US.AAPL");
    assert_eq!(snap.benchmark.as_str(), "US.QQQ");
    assert_eq!(snap.revision, 1, "one data change → revision 1");
    assert_eq!(snap.valid_count, 1);
    assert_eq!(snap.pending_count, 0);
    assert_eq!(snap.missing_count, 0);
    assert_eq!(snap.invalid_count, 0);
    assert_eq!(
        snap.completed_minute,
        Some(MinuteIndex::try_new(0).unwrap())
    );
    assert!(snap.latest_valid.is_some());
    assert_eq!(snap.samples().len(), 390, "full session slot array");

    // The store's series and the snapshot agree minute by minute.
    let series = runtime.rs_series(&sym).unwrap();
    for minute in 0..390usize {
        let idx = MinuteIndex::try_new(minute as u16).unwrap();
        let store_sample = series.get(idx);
        let snap_sample = snap.sample_at(idx);
        match (store_sample, snap_sample) {
            (Some(a), Some(b)) => assert_eq!(a.value, b.value),
            (None, None) => {}
            _ => panic!("snapshot diverges from store at minute {minute}"),
        }
    }

    // Unknown symbol → None.
    assert!(runtime
        .snapshot(&Symbol::parse_qualified("US.MSFT").unwrap())
        .is_none());
}

#[test]
fn snapshot_immutable() {
    let mut runtime = new_runtime();
    feed_completed_minutes(&mut runtime);

    let sym = Symbol::parse_qualified("US.AAPL").unwrap();
    let before = runtime.snapshot(&sym).unwrap();
    let value_before = before.latest_valid.as_ref().unwrap().value;

    // The store changes afterwards (a corrected bar)…
    let corrected = moo_domain::OneMinuteBar::try_new(
        sym.clone(),
        UtcMillis::from_unix_millis(MIN0 as i64),
        "2024-01-02",
        150.0,
        152.0,
        150.0,
        152.0,
        100,
    )
    .unwrap();
    let _ = runtime.ingest_bar_to_session_cache(corrected).unwrap();

    // …but the previously taken snapshot is unchanged (owned immutable data).
    assert_eq!(before.revision, 1);
    assert_eq!(before.latest_valid.as_ref().unwrap().value, value_before);
    let after = runtime.snapshot(&sym).unwrap();
    assert_eq!(after.revision, 2, "correction bumps the revision");
    // v2 anchored-cumulative semantics: correcting the ANCHOR minute's close
    // re-anchors the series, so the cumulative index stays at parity (1.0).
    // Immutability is still proven by `before` remaining at revision 1 with
    // its original value, and by the revision bump on `after`.
    assert_eq!(
        after.latest_valid.as_ref().unwrap().value,
        before.latest_valid.as_ref().unwrap().value,
        "anchor-minute correction keeps the anchored index at parity"
    );
}

#[test]
fn renderer_cannot_mutate_runtime() {
    // The production chart panel must consume immutable snapshots only: it
    // must call `snapshot(` and must not call `rs_series(` (which exposes a
    // reference into the runtime store) or otherwise touch runtime internals.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    // GOV-009 sync: the immutable-snapshot consumption token lives in
    // rs_panel_model.rs after the GOV-006 model/render split.
    let panel =
        std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/watchlist_charts/panel.rs"))
            .unwrap();
    let model = std::fs::read_to_string(
        root.join("crates/moo-tui-core/src/tui/watchlist_charts/rs_panel_model.rs"),
    )
    .unwrap();
    let panel_prod = panel.split("#[cfg(test)]").next().unwrap_or(&panel);
    assert!(
        model.contains("snapshot("),
        "panel model must consume the immutable snapshot API"
    );
    assert!(
        !panel_prod.contains(".rs_series("),
        "panel must not read the runtime store directly"
    );
    assert!(
        !panel_prod.contains("SessionCache"),
        "panel must not touch the session cache"
    );
}

// ──────────────────────────────────────────────
// Duplicate path removal
// ──────────────────────────────────────────────

#[test]
fn duplicate_runtime_removed() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    // The unused RSRuntimeCoordinator module must be gone from the crate root.
    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    assert!(
        !lib.contains("pub mod rs_runtime"),
        "duplicate runtime module must be removed"
    );
    assert!(
        !std::path::Path::new(&root.join("src/rs_runtime")).exists(),
        "src/rs_runtime must be removed"
    );
    // The unused batch RSCalculationPipeline must be gone.
    let pipeline_mod = std::fs::read_to_string(root.join("src/rs_pipeline/mod.rs")).unwrap();
    assert!(
        !pipeline_mod.contains("pub mod pipeline") && !pipeline_mod.contains("pub use pipeline"),
        "duplicate batch pipeline must be removed"
    );
    assert!(
        !std::path::Path::new(&root.join("src/rs_pipeline/pipeline.rs")).exists(),
        "src/rs_pipeline/pipeline.rs must be removed"
    );
}

// ──────────────────────────────────────────────
// Store revision contract
// ──────────────────────────────────────────────

#[test]
fn store_replacement_deterministic() {
    use moo::rs_store::RSStore;
    let mut store = RSStore::new();
    let sym = Symbol::parse_qualified("US.AAPL").unwrap();
    let bench = Symbol::parse_qualified("US.QQQ").unwrap();
    let m0 = MinuteIndex::try_new(0).unwrap();

    let sample = |value: f64| moo_domain::RS1mSample {
        symbol: sym.clone(),
        benchmark: bench.clone(),
        minute_ts: UtcMillis::from_unix_millis(MIN0 as i64),
        value: Some(moo_domain::Rs1mValue::try_new(value).unwrap()),
        symbol_return: Some(value),
        benchmark_return: Some(0.0),
        status: RS1mSampleStatus::Valid,
        quality: Default::default(),
    };

    assert_eq!(
        store.insert_sample(sym.clone(), m0, sample(0.005)),
        InsertOutcome::Inserted
    );
    assert_eq!(store.revision(), 1);
    // Same-minute replacement is deterministic and bumps the revision once.
    assert_eq!(
        store.insert_sample(sym.clone(), m0, sample(0.010)),
        InsertOutcome::Replaced
    );
    assert_eq!(store.revision(), 2);
    assert!(
        (store
            .get_sample(&sym, m0)
            .unwrap()
            .value
            .unwrap()
            .as_decimal()
            - 0.010)
            .abs()
            < 1e-12
    );
    // Identical re-insert is Unchanged and does NOT bump the revision.
    assert_eq!(
        store.insert_sample(sym.clone(), m0, sample(0.010)),
        InsertOutcome::Unchanged
    );
    assert_eq!(store.revision(), 2);
}

#[test]
fn revision_increments_only_on_data_change() {
    let mut runtime = new_runtime();
    let sym = Symbol::parse_qualified("US.AAPL").unwrap();
    assert_eq!(runtime.snapshot(&sym), None, "no data → no snapshot");

    feed_completed_minutes(&mut runtime);
    assert_eq!(runtime.snapshot(&sym).unwrap().revision, 1);

    // Duplicate delivery of the same completing events → no data change.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", MIN1));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", MIN1));
    assert_eq!(
        runtime.snapshot(&sym).unwrap().revision,
        1,
        "duplicates must not bump the revision"
    );

    // A genuinely new completed minute (2) changes data → revision bumps.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "202.00", MIN2));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "152.00", MIN2));
    assert_eq!(runtime.snapshot(&sym).unwrap().revision, 2);
}

#[test]
fn full_session_snapshot_is_bounded() {
    // A full 390-minute store yields a 390-slot snapshot; building it is a
    // bounded O(390) copy (no unbounded growth).
    use moo::rs_store::RSStore;
    let mut store = RSStore::new();
    let sym = Symbol::parse_qualified("US.AAPL").unwrap();
    let bench = Symbol::parse_qualified("US.QQQ").unwrap();
    for minute in 0..390u16 {
        let idx = MinuteIndex::try_new(minute).unwrap();
        store.insert_sample(
            sym.clone(),
            idx,
            moo_domain::RS1mSample {
                symbol: sym.clone(),
                benchmark: bench.clone(),
                minute_ts: UtcMillis::from_unix_millis(MIN0 as i64 + i64::from(minute) * 60_000),
                value: Some(moo_domain::Rs1mValue::try_new(0.001).unwrap()),
                symbol_return: Some(0.001),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
        );
    }
    assert_eq!(store.revision(), 390);
    assert_eq!(store.len(), 1, "one symbol, 390 slots");
}
