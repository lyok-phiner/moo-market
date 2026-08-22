//! RS1m Phase 000O.1 — Contract and UI Baseline Freeze.
//!
//! Characterization / baseline-locking tests. These tests pin the CURRENT
//! RS1m contract and the current Top4 chart-panel layout geometry so that
//! later phases cannot accidentally change them.
//!
//! They deliberately do NOT fix or assert-on known defects (symbol-key
//! mismatch, event-ordering hole, session-close flush absence). Those are
//! documented in the Phase 000O.1 report and will get failing-first tests
//! in their own phases.
//!
//! Frozen in this file:
//! - RS1m formula (decimal return spread, same-minute requirement)
//! - calculation version contract (formula string in the reference oracle)
//! - completed-minute gating (BarAggregator rollover → bar; no sample before both bars exist)
//! - RSStore replace-on-same-minute and chronological query semantics
//! - Top4 chart panel layout snapshot (header/rows/columns)
//! - reserved left RS region geometry and degradation thresholds

use moo_domain::{
    calculate_rs1m, DaySeries, MarketDate, MinuteIndex, OneMinuteBar, RS1mSample, RS1mSampleStatus,
    Rs1mValue, SessionCache, SessionId, Symbol, UtcMillis,
};
use ratatui::layout::Rect;

const EPSILON: f64 = 1e-9;
const REGULAR_SESSION_MINUTES: u16 = 390;

fn bar(symbol: &str, open: f64, high: f64, low: f64, close: f64, minute_ms: i64) -> OneMinuteBar {
    OneMinuteBar::try_new(
        Symbol::parse(symbol).unwrap(),
        UtcMillis::from_unix_millis(minute_ms),
        "2024-01-02",
        open,
        high,
        low,
        close,
        1,
    )
    .unwrap()
}

fn calc(t_open: f64, t_close: f64, b_open: f64, b_close: f64) -> f64 {
    calculate_rs1m(
        &bar(
            "AAPL",
            t_open,
            t_open.max(t_close),
            t_open.min(t_close),
            t_close,
            60_000,
        ),
        &bar(
            "QQQ",
            b_open,
            b_open.max(b_close),
            b_open.min(b_close),
            b_close,
            60_000,
        ),
    )
    .unwrap()
    .value
    .unwrap()
    .as_decimal()
}

// ──────────────────────────────────────────────
// 1. Formula contract
// ──────────────────────────────────────────────

#[test]
fn rs1m_formula_contract() {
    // Both up, tracked and benchmark rise equally (1% each) → 0.0
    assert!((calc(100.0, 101.0, 200.0, 202.0)).abs() < EPSILON);
    // Both up, tracked stronger (tracked +1%, benchmark +0.5%) → +0.5pp
    assert!((calc(100.0, 101.0, 200.0, 201.0) - 0.005).abs() < EPSILON);
    // Both down, tracked stronger (tracked -0.3%, benchmark -0.8%) → +0.5pp
    assert!((calc(100.0, 99.7, 200.0, 198.4) - 0.005).abs() < EPSILON);
    // Tracked up, benchmark flat → +1pp
    assert!((calc(100.0, 101.0, 200.0, 200.0) - 0.01).abs() < EPSILON);
    // Tracked flat, benchmark up → -0.5pp
    assert!((calc(100.0, 100.0, 200.0, 201.0) + 0.005).abs() < EPSILON);
    // Value is a decimal return spread, not a percent integer.
    // 101/100 − 201/200 = 0.005 (0.5 percentage points), never 0.5.
    assert!((calc(100.0, 101.0, 200.0, 201.0) - 0.005).abs() < EPSILON);
    // RS1m == 0 means identical relative move; sign convention is positive = stronger.
    assert!(calc(101.0, 101.0, 202.0, 202.0) > 0.0 || calc(101.0, 101.0, 202.0, 202.0) >= 0.0);
}

// ──────────────────────────────────────────────
// 2. Same-minute / alignment contract
// ──────────────────────────────────────────────

#[test]
fn rs1m_same_minute_contract() {
    // Mismatched minute timestamps are a typed error.
    let tracked = bar("AAPL", 100.0, 101.0, 99.0, 100.5, 60_000);
    let benchmark = bar("QQQ", 200.0, 201.0, 199.0, 200.5, 120_000);
    assert!(matches!(
        calculate_rs1m(&tracked, &benchmark),
        Err(moo_domain::DomainError::MismatchedMinute { .. })
    ));

    // Same tracked and benchmark symbol is a typed error.
    let same = bar("AAPL", 100.0, 101.0, 99.0, 100.5, 60_000);
    assert!(matches!(
        calculate_rs1m(&tracked, &same),
        Err(moo_domain::DomainError::SameTrackedAndBenchmarkSymbol { .. })
    ));

    // Non-finite values are rejected at the value boundary.
    assert!(Rs1mValue::try_new(f64::NAN).is_err());
    assert!(Rs1mValue::try_new(f64::INFINITY).is_err());

    // Minute index contract: 0..389 valid, 390 rejected.
    assert!(MinuteIndex::try_new(0).is_ok());
    assert!(MinuteIndex::try_new(REGULAR_SESSION_MINUTES - 1).is_ok());
    assert!(MinuteIndex::try_new(REGULAR_SESSION_MINUTES).is_err());
    assert_eq!(moo_domain::REGULAR_SESSION_MINUTES, 390);

    // Session minute mapping (2024-01-02, EST): minute 0 = 09:30 ET.
    let sid = SessionId::new(MarketDate::new(2024, 1, 2));
    let m0 = MinuteIndex::try_new(0).unwrap();
    let m389 = MinuteIndex::try_new(389).unwrap();
    assert_eq!(
        sid.timestamp_for_index(m0).as_unix_millis(),
        1_704_205_800_000
    );
    assert_eq!(
        sid.timestamp_for_index(m389).as_unix_millis(),
        1_704_205_800_000 + 389 * 60_000
    );
    assert_eq!(
        MinuteIndex::from_session_timestamp(sid, sid.timestamp_for_index(m0)).unwrap(),
        m0
    );
    assert_eq!(
        MinuteIndex::from_session_timestamp(sid, sid.timestamp_for_index(m389)).unwrap(),
        m389
    );
}

// ──────────────────────────────────────────────
// 3. Calculation version contract
// ──────────────────────────────────────────────

#[test]
fn rs1m_calculation_version_contract() {
    // The formula string in the reference oracle is the frozen contract.
    // Any formula change MUST update this string and the oracle in lockstep.
    const FROZEN_FORMULA: &str =
        "(tracked_close/tracked_open - 1) - (benchmark_close/benchmark_open - 1)";

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/rs1m/phase9a/reference_values.json");
    let text = std::fs::read_to_string(&path).expect("fixture file exists");
    let json: serde_json::Value = serde_json::from_str(&text).expect("fixture is valid JSON");
    assert_eq!(
        json["formula"].as_str().expect("formula field"),
        FROZEN_FORMULA,
        "RS1m formula string must stay frozen"
    );

    // Every oracle case recomputes to its pinned expected value.
    let cases = json["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 6, "oracle case count is part of the contract");
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let t_open = c["tracked_open"].as_f64().unwrap();
        let t_close = c["tracked_close"].as_f64().unwrap();
        let b_open = c["benchmark_open"].as_f64().unwrap();
        let b_close = c["benchmark_close"].as_f64().unwrap();
        let expected = c["expected"].as_f64().unwrap();
        let actual = calc(t_open, t_close, b_open, b_close);
        assert!(
            (actual - expected).abs() < 1e-12,
            "oracle case {name}: expected {expected}, got {actual}"
        );
    }

    // No percent scaling: a stored Rs1mValue of 0.001 is the decimal 0.001.
    let v = Rs1mValue::try_new(0.001).unwrap();
    assert_eq!(v.as_decimal(), 0.001);
}

// ──────────────────────────────────────────────
// 4. Completed-minute-only contract
// ──────────────────────────────────────────────

#[test]
fn rs1m_completed_bar_only_contract() {
    use moo::bar_aggregator::BarAggregator;
    use moo::normalizer::NormalizedMarketEvent;
    use moo::normalizer::NormalizedPayload;

    let mut agg = BarAggregator::new("2024-01-02");
    let mk_ev = |security: &str, price: &str, ts: u64| NormalizedMarketEvent {
        security: security.to_string(),
        sub_type: "BasicQuote".to_string(),
        timestamp_ms: ts,
        payload: NormalizedPayload::QuoteData {
            last_price: Some(price.to_string()),
            volume: Some(100),
            change_rate: None,
        },
    };

    // Ticks within the same minute never produce a completed bar.
    assert!(agg
        .ingest(&mk_ev("AAPL", "150.00", 1_704_205_800_000))
        .is_none());
    assert!(agg
        .ingest(&mk_ev("AAPL", "151.00", 1_704_205_800_000))
        .is_none());
    assert!(agg
        .ingest(&mk_ev("QQQ", "200.00", 1_704_205_800_000))
        .is_none());
    assert!(agg
        .ingest(&mk_ev("QQQ", "201.00", 1_704_205_800_000))
        .is_none());

    // The first tick of the next minute completes the previous minute's bar.
    let rollover = agg
        .ingest(&mk_ev("AAPL", "151.50", 1_704_205_860_000))
        .expect("next-minute tick must roll over AAPL minute 0");
    assert_eq!(rollover.bar.open, 150.00);
    assert_eq!(rollover.bar.close, 151.00);
    assert_eq!(rollover.bar.minute_ts.as_unix_millis(), 1_704_205_800_000);
    assert_eq!(rollover.tick_count, 2);

    // finalize_all flushes pending buckets (the only existing flush surface).
    let pending = agg.finalize_all();
    assert!(pending.iter().any(|o| o.bar.symbol.as_str() == "QQQ"));

    // SessionCache never fabricates bars: missing sides yield typed statuses.
    let sid = SessionId::new(MarketDate::new(2024, 1, 2));
    let mut cache = SessionCache::new(sid);
    let m0 = MinuteIndex::try_new(0).unwrap();
    let tracked = Symbol::parse("AAPL").unwrap();
    let benchmark = Symbol::parse("QQQ").unwrap();
    assert_eq!(
        cache
            .calculate_minute(&tracked, &benchmark, m0)
            .unwrap()
            .status,
        RS1mSampleStatus::MissingBothBars
    );
    cache
        .insert_bar(bar("AAPL", 100.0, 101.0, 99.0, 100.5, 1_704_205_800_000))
        .unwrap();
    assert_eq!(
        cache
            .calculate_minute(&tracked, &benchmark, m0)
            .unwrap()
            .status,
        RS1mSampleStatus::MissingBenchmarkBar
    );
}

#[test]
fn rs1m_runtime_produces_sample_only_after_completed_minute() {
    use moo::app::runtime::RSPipelineRuntime;
    use moo::normalizer::{NormalizedMarketEvent, NormalizedPayload};

    let mut runtime = RSPipelineRuntime::new();
    // Phase 000O.2: runtime boundary now requires canonical market-qualified
    // identities, matching the production registration path.
    runtime
        .add_tracked_symbol(
            Symbol::parse("US.AAPL").unwrap(),
            Symbol::parse("US.QQQ").unwrap(),
        )
        .unwrap();
    runtime.start_session(SessionId::new(MarketDate::new(2024, 1, 2)));

    let mk_ev = |security: &str, price: &str, ts: u64| NormalizedMarketEvent {
        security: security.to_string(),
        sub_type: "BasicQuote".to_string(),
        timestamp_ms: ts,
        payload: NormalizedPayload::QuoteData {
            last_price: Some(price.to_string()),
            volume: Some(100),
            change_rate: None,
        },
    };
    let min0 = 1_704_205_800_000u64;
    let min1 = 1_704_205_860_000u64;

    // Two same-minute ticks per symbol: no completed minute, no RS1m sample.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "200.00", min0));
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.00", min0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "150.00", min0));
    let _ = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.00", min0));
    let aapl = Symbol::parse("US.AAPL").unwrap();
    assert_eq!(runtime.health.samples_valid_total, 0);
    assert!(
        runtime.rs_series(&aapl).map_or(0, |s| s.len_present()) == 0,
        "no sample may exist before any minute completes"
    );

    // Benchmark completes minute 0 first, then tracked completes minute 0.
    let _ = runtime.process_normalized_event(&mk_ev("US.QQQ", "201.50", min1));
    let last = runtime.process_normalized_event(&mk_ev("US.AAPL", "151.50", min1));

    // Exactly one final sample exists for the completed minute, and it is Valid.
    let series: &DaySeries<RS1mSample> = runtime.rs_series(&aapl).expect("AAPL series exists");
    assert_eq!(
        series.len_present(),
        1,
        "one final sample per completed minute"
    );
    let (idx, sample) = series.iter_present().next().unwrap();
    assert_eq!(idx.value(), 0);
    assert_eq!(sample.status, RS1mSampleStatus::Valid);
    // cumulative_session_v2 stores the ANCHORED CUMULATIVE INDEX (1.0 =
    // parity at the anchor minute); minute 0 is the anchor → exactly 1.0.
    let expected = 1.0;
    assert!((sample.value.unwrap().as_decimal() - expected).abs() < 1e-9);
    assert!(
        last.is_some(),
        "the completing call returns the stored sample"
    );
    assert_eq!(runtime.health.samples_valid_total, 1);
}

// ──────────────────────────────────────────────
// 5. RSStore replace semantics
// ──────────────────────────────────────────────

#[test]
fn rs_store_replace_same_minute_contract() {
    use moo::rs_store::RSStore;
    use moo_domain::InsertOutcome;

    let mut store = RSStore::new();
    let sym = Symbol::parse("AAPL").unwrap();
    let bench = Symbol::parse("QQQ").unwrap();
    let m0 = MinuteIndex::try_new(0).unwrap();
    let m1 = MinuteIndex::try_new(1).unwrap();

    let sample = |minute: u16, value: f64| RS1mSample {
        symbol: sym.clone(),
        benchmark: bench.clone(),
        minute_ts: UtcMillis::from_unix_millis(i64::from(minute) * 60_000),
        value: Some(Rs1mValue::try_new(value).unwrap()),
        symbol_return: Some(value),
        benchmark_return: Some(0.0),
        status: RS1mSampleStatus::Valid,
        quality: Default::default(),
    };

    // Fresh minute → Inserted; same minute again → Replaced.
    assert_eq!(
        store.insert_sample(sym.clone(), m0, sample(0, 0.005)),
        InsertOutcome::Inserted
    );
    assert_eq!(
        store.insert_sample(sym.clone(), m0, sample(0, 0.010)),
        InsertOutcome::Replaced
    );
    // Different minute → Inserted.
    assert_eq!(
        store.insert_sample(sym.clone(), m1, sample(1, 0.020)),
        InsertOutcome::Inserted
    );

    // get_sample returns the latest replacement.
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
    // One symbol, two minutes → len is 1 (symbols keyed, minutes slotted).
    assert_eq!(store.len(), 1);
}

// ──────────────────────────────────────────────
// 6. RSStore chronological query contract
// ──────────────────────────────────────────────

#[test]
fn rs_store_chronological_query_contract() {
    use moo::rs_store::RSStore;

    let mut store = RSStore::new();
    let sym = Symbol::parse("AAPL").unwrap();
    let bench = Symbol::parse("QQQ").unwrap();
    let sample = |minute: u16, value: f64| RS1mSample {
        symbol: sym.clone(),
        benchmark: bench.clone(),
        minute_ts: UtcMillis::from_unix_millis(i64::from(minute) * 60_000),
        value: Some(Rs1mValue::try_new(value).unwrap()),
        symbol_return: Some(value),
        benchmark_return: Some(0.0),
        status: RS1mSampleStatus::Valid,
        quality: Default::default(),
    };

    // Insert out of order; iteration must be chronological (slot-based).
    for m in [5u16, 2, 0, 389, 7] {
        let idx = MinuteIndex::try_new(m).unwrap();
        store.insert_sample(sym.clone(), idx, sample(m, f64::from(m) * 0.001));
    }
    let series = store.series(&sym).unwrap();
    let minutes: Vec<u16> = series.iter_present().map(|(i, _)| i.value()).collect();
    assert_eq!(minutes, vec![0, 2, 5, 7, 389]);
    // Fixed 390-slot capacity per symbol.
    assert_eq!(series.capacity_minutes(), REGULAR_SESSION_MINUTES as usize);
    // Unknown symbol queries are None.
    assert!(store.series(&Symbol::parse("UNKNOWN").unwrap()).is_none());
}

// ──────────────────────────────────────────────
// 7. Current Top4 layout snapshot
// ──────────────────────────────────────────────

#[test]
fn current_intraday_layout_snapshot() {
    use moo_tui_core::tui::watchlist_charts::layout::{
        compute_chart_panel_layout, HEADER_HEIGHT, INFO_COLUMN_MAX_WIDTH, INFO_COLUMN_MIN_WIDTH,
        SEPARATOR_WIDTH,
    };

    let area = Rect::new(2, 1, 120, 23);
    let layout = compute_chart_panel_layout(area, 24);

    // Header occupies the first 3 rows.
    assert_eq!(layout.header.x, 2);
    assert_eq!(layout.header.y, 1);
    assert_eq!(layout.header.width, 120);
    assert_eq!(layout.header.height, HEADER_HEIGHT);

    // Body 20 rows split evenly into 4 rows of 5.
    let rows = &layout.rows;
    assert_eq!(rows[0].info.y, 4);
    assert_eq!(rows[0].info.height, 5);
    assert_eq!(rows[1].info.y, 9);
    assert_eq!(rows[2].info.y, 14);
    assert_eq!(rows[3].info.y, 19);
    assert_eq!(rows[3].info.y + rows[3].info.height, 24); // area bottom

    // Columns: Info (clamped 22..30) + 2 separators + Intraday | RS.
    // v0.0.6 (LCOL series): the price/intraday chart is the primary (left)
    // column and RS is the right column; widths are proportional, not 50/50.
    assert_eq!(rows[0].info.width, 24);
    assert_eq!(rows[0].rs_chart.width, 32);
    assert_eq!(rows[0].intraday_chart.width, 62);
    assert_eq!(
        rows[0].info.width
            + SEPARATOR_WIDTH * 2
            + rows[0].rs_chart.width
            + rows[0].intraday_chart.width,
        area.width
    );

    // Geometry invariants.
    assert_eq!(INFO_COLUMN_MIN_WIDTH, 22);
    assert_eq!(INFO_COLUMN_MAX_WIDTH, 30);
    assert_eq!(SEPARATOR_WIDTH, 1);
    for row in rows {
        // v0.0.6 column order: Info | Intraday (primary) | RS.
        assert!(row.info.x < row.intraday_chart.x && row.intraday_chart.x < row.rs_chart.x);
        assert_eq!(
            row.info.x + row.info.width + SEPARATOR_WIDTH,
            row.intraday_chart.x
        );
        assert_eq!(
            row.intraday_chart.x + row.intraday_chart.width + SEPARATOR_WIDTH,
            row.rs_chart.x
        );
        // Four cards share identical column widths.
        assert_eq!(row.info.width, rows[0].info.width);
        assert_eq!(row.rs_chart.width, rows[0].rs_chart.width);
        assert_eq!(row.intraday_chart.width, rows[0].intraday_chart.width);
    }
}

// ──────────────────────────────────────────────
// 8. Reserved left panel geometry
// ──────────────────────────────────────────────

#[test]
fn reserved_left_panel_geometry() {
    use moo_tui_core::tui::watchlist_charts::layout::{
        compute_chart_panel_layout, panel_display_mode, RowDisplayMode, COMPACT_MODE_MIN_WIDTH,
        FULL_MODE_MIN_WIDTH,
    };

    // v0.0.6 (LCOL series): the price/intraday chart is the left (primary)
    // column and the RS region is the right column.
    for width in [28u16, 40, 65, 90, 120, 200] {
        let layout = compute_chart_panel_layout(Rect::new(0, 0, width, 20), 24);
        for row in &layout.rows {
            assert!(
                row.intraday_chart.x < row.rs_chart.x,
                "price chart must sit left of the RS region at width {width}"
            );
        }
    }

    // Exact degradation of the reserved left region at the production
    // info-width hint (24): rs_w = floor((row_width − 26) / 2).
    // row width 26 → 0 (region collapses), 28 → 1, 30 → 2.
    let w26 = compute_chart_panel_layout(Rect::new(0, 0, 26, 20), 24);
    assert_eq!(w26.rows[0].rs_chart.width, 0);
    assert_eq!(w26.rows[0].intraday_chart.width, 0);
    let w28 = compute_chart_panel_layout(Rect::new(0, 0, 28, 20), 24);
    assert_eq!(w28.rows[0].rs_chart.width, 1);
    assert_eq!(w28.rows[0].intraday_chart.width, 1);
    let w30 = compute_chart_panel_layout(Rect::new(0, 0, 30, 20), 24);
    assert_eq!(w30.rows[0].rs_chart.width, 2);

    // Narrow terminals must not panic and must keep geometry consistent.
    let tiny = compute_chart_panel_layout(Rect::new(0, 0, 20, 4), 24);
    assert_eq!(tiny.rows[0].info.width, 20);
    assert_eq!(tiny.rows[0].rs_chart.width, 0);
    assert_eq!(tiny.rows[0].intraday_chart.width, 0);

    // Responsive thresholds (per-row width).
    assert_eq!(
        RowDisplayMode::from_width(FULL_MODE_MIN_WIDTH),
        RowDisplayMode::Full
    );
    assert_eq!(
        RowDisplayMode::from_width(FULL_MODE_MIN_WIDTH - 1),
        RowDisplayMode::Compact
    );
    assert_eq!(
        RowDisplayMode::from_width(COMPACT_MODE_MIN_WIDTH),
        RowDisplayMode::Compact
    );
    assert_eq!(
        RowDisplayMode::from_width(COMPACT_MODE_MIN_WIDTH - 1),
        RowDisplayMode::Narrow
    );
    assert_eq!(
        panel_display_mode(Rect::new(0, 0, 120, 20)),
        RowDisplayMode::Full
    );
    assert_eq!(
        panel_display_mode(Rect::new(0, 0, 65, 20)),
        RowDisplayMode::Compact
    );
    assert_eq!(
        panel_display_mode(Rect::new(0, 0, 64, 20)),
        RowDisplayMode::Narrow
    );
}
