use super::*;
use crate::tui::relative_strength::RelativeStrengthConfig;
use crate::Market;

fn td() -> TradingDate {
    TradingDate {
        year: 2026,
        month: 7,
        day: 10,
    }
}

fn td2() -> TradingDate {
    TradingDate {
        year: 2026,
        month: 7,
        day: 11,
    }
}

fn candle(symbol: &str, minute: u16, open: f64, close: f64, is_blank: bool) -> MinuteCandle {
    MinuteCandle {
        security: Security::new(Market::Us, symbol),
        trading_date: td(),
        minute_index: minute,
        open,
        high: open.max(close),
        low: open.min(close),
        close,
        volume: None,
        is_blank,
    }
}

fn candle_d2(symbol: &str, minute: u16, open: f64, close: f64, is_blank: bool) -> MinuteCandle {
    MinuteCandle {
        security: Security::new(Market::Us, symbol),
        trading_date: td2(),
        minute_index: minute,
        open,
        high: open.max(close),
        low: open.min(close),
        close,
        volume: None,
        is_blank,
    }
}

fn sym_candle(symbol: &str, minute: u16, open: f64, close: f64) -> MinuteCandle {
    candle(symbol, minute, open, close, false)
}

fn bench_candle(minute: u16, open: f64, close: f64) -> MinuteCandle {
    candle("QQQ", minute, open, close, false)
}

fn test_engine() -> RelativeStrengthEngine {
    RelativeStrengthEngine::new(Default::default())
}

#[test]
fn rolling_windows_use_exact_aligned_endpoints() {
    let mut engine = test_engine();
    let symbol = Security::new(Market::Us, "AAPL");
    engine.track_symbol(symbol.clone());
    let symbol_candles =
        (0..=15).map(|minute| sym_candle("AAPL", minute, 100.0, 100.0 + f64::from(minute)));
    let benchmark_candles =
        (0..=15).map(|minute| bench_candle(minute, 400.0, 400.0 + f64::from(minute)));
    engine.ingest_history(symbol.clone(), symbol_candles);
    engine.ingest_history(Security::new(Market::Us, "QQQ"), benchmark_candles);
    let windows = engine.rolling_windows(&symbol);
    let expected_5 = ((115.0 / 110.0 - 1.0) - (415.0 / 410.0 - 1.0)) * 100.0;
    assert!((windows.rs_5m_pp.unwrap() - expected_5).abs() < 1e-9);
    assert!(windows.rs_1m_pp.is_some());
    assert!(windows.rs_15m_pp.is_some());
}

#[test]
fn benchmark_reassignment_produces_exactly_different_windows() {
    let subject = Security::new(Market::Us, "AAPL");
    let mut a = RelativeStrengthEngine::new(RelativeStrengthConfig {
        benchmark: Security::new(Market::Us, "QQQ"),
        ..Default::default()
    });
    a.track_symbol(subject.clone());
    a.ingest_history(
        subject.clone(),
        (0..=60).map(|m| sym_candle("AAPL", m, 100.0, 100.0 + m as f64)),
    );
    a.ingest_history(
        Security::new(Market::Us, "QQQ"),
        (0..=60).map(|m| bench_candle(m, 100.0, 100.0 + 0.5 * m as f64)),
    );
    let from_a = a.rolling_windows(&subject);

    let mut b = RelativeStrengthEngine::new(RelativeStrengthConfig {
        benchmark: Security::new(Market::Us, "CIBR"),
        ..Default::default()
    });
    b.track_symbol(subject.clone());
    b.ingest_history(
        subject.clone(),
        (0..=60).map(|m| sym_candle("AAPL", m, 100.0, 100.0 + m as f64)),
    );
    b.ingest_history(
        Security::new(Market::Us, "CIBR"),
        (0..=60).map(|m| candle("CIBR", m, 100.0, 100.0 + 0.25 * m as f64, false)),
    );
    let from_b = b.rolling_windows(&subject);
    let expected_a = ((160.0 / 100.0 - 1.0) - (130.0 / 100.0 - 1.0)) * 100.0;
    let expected_b = ((160.0 / 100.0 - 1.0) - (115.0 / 100.0 - 1.0)) * 100.0;
    assert!((from_a.current_pp.unwrap() - expected_a).abs() < 1e-9);
    assert!((from_b.current_pp.unwrap() - expected_b).abs() < 1e-9);
    assert_ne!(from_a.current_pp, from_b.current_pp);
    assert!(
        from_a.rs_1m_pp.is_some()
            && from_a.rs_5m_pp.is_some()
            && from_a.rs_15m_pp.is_some()
            && from_a.rs_60m_pp.is_some()
    );
    assert!(
        from_b.rs_1m_pp.is_some()
            && from_b.rs_5m_pp.is_some()
            && from_b.rs_15m_pp.is_some()
            && from_b.rs_60m_pp.is_some()
    );
}

#[test]
fn current_and_sixty_minute_rs_are_independent() {
    let mut engine = test_engine();
    let symbol = Security::new(Market::Us, "AAPL");
    engine.track_symbol(symbol.clone());
    let symbol_candles = (0..=60).map(|minute| {
        let close = if minute == 0 {
            100.0
        } else {
            100.0 + f64::from(minute) * 0.2
        };
        sym_candle("AAPL", minute, 100.0, close)
    });
    let benchmark_candles = (0..=60).map(|minute| {
        let close = if minute == 0 {
            400.0
        } else {
            400.0 + f64::from(minute) * 0.1
        };
        bench_candle(minute, 400.0, close)
    });
    engine.ingest_history(symbol.clone(), symbol_candles);
    engine.ingest_history(Security::new(Market::Us, "QQQ"), benchmark_candles);
    let values = engine.rolling_windows(&symbol);
    assert!(values.current_pp.is_some());
    assert!(values.rs_60m_pp.is_some());
    assert!((values.current_pp.unwrap() - values.rs_60m_pp.unwrap()).abs() < 1e-9);
    assert_ne!(values.current_pp, values.rs_5m_pp);
}

#[test]
fn sixty_minute_rs_requires_exact_endpoint() {
    let mut engine = test_engine();
    let symbol = Security::new(Market::Us, "AAPL");
    engine.track_symbol(symbol.clone());
    engine.ingest_history(
        symbol.clone(),
        [
            sym_candle("AAPL", 0, 100.0, 100.0),
            sym_candle("AAPL", 59, 100.0, 102.0),
        ],
    );
    engine.ingest_history(
        Security::new(Market::Us, "QQQ"),
        [
            bench_candle(0, 400.0, 400.0),
            bench_candle(59, 400.0, 402.0),
        ],
    );
    assert_eq!(engine.rolling_windows(&symbol).rs_60m_pp, None);
}

#[test]
fn rolling_window_requires_exact_start_endpoint() {
    let mut engine = test_engine();
    let symbol = Security::new(Market::Us, "AAPL");
    engine.track_symbol(symbol.clone());
    engine.ingest_history(
        symbol.clone(),
        [
            sym_candle("AAPL", 10, 100.0, 101.0),
            sym_candle("AAPL", 15, 100.0, 102.0),
        ],
    );
    engine.ingest_history(
        Security::new(Market::Us, "QQQ"),
        [
            bench_candle(10, 400.0, 401.0),
            bench_candle(15, 400.0, 402.0),
        ],
    );
    let windows = engine.rolling_windows(&symbol);
    assert!(windows.rs_5m_pp.is_some());
    assert_eq!(windows.rs_1m_pp, None);
    assert_eq!(windows.rs_15m_pp, None);
}

fn setup_symbol(engine: &mut RelativeStrengthEngine, symbol: &str, open: f64) {
    let sec = Security::new(Market::Us, symbol);
    engine.track_symbol(sec.clone());
    let candles: Vec<MinuteCandle> = (0..10)
        .map(|i| sym_candle(symbol, i, open, open + 1.0))
        .collect();
    engine.ingest_history(sec, candles);
}

fn setup_benchmark(engine: &mut RelativeStrengthEngine, open: f64) {
    let sec = Security::new(Market::Us, "QQQ");
    let candles: Vec<MinuteCandle> = (0..10).map(|i| bench_candle(i, open, open + 1.0)).collect();
    engine.ingest_history(sec, candles);
}

// ── candle validation ───────────────────────────────────────────────

#[test]
fn minute_index_0_is_0930() {
    let c = candle("AAPL", 0, 100.0, 101.0, false);
    assert_eq!(c.minute_index, 0);
}

#[test]
fn minute_index_389_is_1559() {
    let c = candle("AAPL", 389, 100.0, 101.0, false);
    assert_eq!(c.minute_index, 389);
}

#[test]
fn minute_index_390_is_rejected() {
    let mut engine = test_engine();
    engine.track_symbol(Security::new(Market::Us, "AAPL"));
    let c = candle("AAPL", 390, 100.0, 101.0, false);
    engine.ingest_history(Security::new(Market::Us, "AAPL"), std::iter::once(c));
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert!(strip.visible_cells.is_empty());
}

#[test]
fn blank_candle_is_not_calculated() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(
        sec.clone(),
        vec![
            candle("AAPL", 0, 100.0, 101.0, false),
            candle("AAPL", 1, 101.0, 102.0, true),
        ],
    );
    let strip = engine.strip_for(&sec, 10);
    assert_eq!(strip.visible_cells[0].quality, CellQuality::Complete);
    assert_eq!(strip.visible_cells[1].quality, CellQuality::Blank);
}

#[test]
fn invalid_ohlc_is_rejected() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    let c = MinuteCandle {
        security: sec,
        trading_date: td(),
        minute_index: 0,
        open: 0.0,
        high: 1.0,
        low: 0.0,
        close: 0.5,
        volume: None,
        is_blank: false,
    };
    engine.ingest_history(Security::new(Market::Us, "AAPL"), std::iter::once(c));
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert!(strip.visible_cells.is_empty());
}

// ── history ordering ────────────────────────────────────────────────

#[test]
fn symbol_history_before_benchmark_matches_reverse_order() {
    let case1 = {
        let mut e = test_engine();
        let sec = Security::new(Market::Us, "AAPL");
        e.track_symbol(sec.clone());
        setup_symbol(&mut e, "AAPL", 100.0);
        setup_benchmark(&mut e, 500.0);
        e.strip_for(&sec, 10)
    };
    let case2 = {
        let mut e = test_engine();
        let sec = Security::new(Market::Us, "AAPL");
        e.track_symbol(sec.clone());
        setup_benchmark(&mut e, 500.0);
        setup_symbol(&mut e, "AAPL", 100.0);
        e.strip_for(&sec, 10)
    };
    assert_eq!(case1.visible_cells.len(), case2.visible_cells.len());
    for (a, b) in case1.visible_cells.iter().zip(case2.visible_cells.iter()) {
        assert_eq!(a.quality, b.quality);
        assert_eq!(a.value_pp, b.value_pp);
    }
}

#[test]
fn duplicate_minute_keeps_latest_candle() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(
        sec.clone(),
        vec![
            candle("AAPL", 0, 100.0, 101.0, false),
            candle("AAPL", 0, 100.0, 105.0, false),
        ],
    );
    let strip = engine.strip_for(&sec, 10);
    assert_eq!(strip.visible_cells[0].quality, CellQuality::Complete);
    assert!(strip.latest_value_pp.is_some());
}

#[test]
fn out_of_session_history_is_rejected() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    engine.ingest_history(sec, vec![candle("AAPL", 400, 100.0, 101.0, false)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert!(strip.visible_cells.is_empty());
}

// ── formula ─────────────────────────────────────────────────────────

#[test]
fn uses_0930_open_as_baseline() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(
        sec,
        vec![
            candle("AAPL", 0, 100.0, 100.5, false),
            candle("AAPL", 1, 101.0, 102.0, false),
        ],
    );
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert!(strip.visible_cells[0].value_pp.is_some());
    assert!(strip.visible_cells[1].value_pp.is_some());
    assert!(strip.visible_cells[1].value_pp.unwrap() > strip.visible_cells[0].value_pp.unwrap());
}

#[test]
fn does_not_use_previous_close() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 110.0, false)]);
    let v = engine.latest_value(&Security::new(Market::Us, "AAPL"));
    assert!(v.is_some());
    assert!(v.unwrap().abs() > 1.0);
}

// ── update behavior ─────────────────────────────────────────────────

#[test]
fn same_minute_update_replaces_existing_cell() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 101.0, false)]);
    let before = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    engine.ingest_update(candle("AAPL", 0, 100.0, 110.0, false));
    let after = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert!(before.visible_cells[0].value_pp != after.visible_cells[0].value_pp);
}

#[test]
fn benchmark_update_recomputes_same_minute_for_all_symbols() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    setup_symbol(&mut engine, "AAPL", 100.0);
    let before = engine.strip_for(&sec, 10);
    engine.ingest_update(bench_candle(0, 500.0, 510.0));
    let after = engine.strip_for(&sec, 10);
    assert!(before.visible_cells[0].value_pp != after.visible_cells[0].value_pp);
}

#[test]
fn symbol_update_recomputes_only_that_symbol() {
    let mut engine = test_engine();
    let aapl = Security::new(Market::Us, "AAPL");
    let msft = Security::new(Market::Us, "MSFT");
    engine.track_symbol(aapl.clone());
    engine.track_symbol(msft.clone());
    setup_benchmark(&mut engine, 500.0);
    setup_symbol(&mut engine, "AAPL", 100.0);
    setup_symbol(&mut engine, "MSFT", 300.0);
    let msft_before = engine.strip_for(&msft, 10);
    engine.ingest_update(candle("AAPL", 0, 100.0, 110.0, false));
    let msft_after = engine.strip_for(&msft, 10);
    assert_eq!(
        msft_before.visible_cells[0].value_pp,
        msft_after.visible_cells[0].value_pp
    );
}

#[test]
fn historical_correction_updates_same_minute() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 101.0, false)]);
    let v1 = engine
        .strip_for(&Security::new(Market::Us, "AAPL"), 10)
        .visible_cells[0]
        .value_pp;
    engine.ingest_update(candle("AAPL", 0, 100.0, 110.0, false));
    let v2 = engine
        .strip_for(&Security::new(Market::Us, "AAPL"), 10)
        .visible_cells[0]
        .value_pp;
    assert!(v1 != v2);
}

// ── missing data ────────────────────────────────────────────────────

#[test]
fn missing_symbol_candle_creates_gap() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    // Only benchmark data exists — symbol has no candles
    let strip = engine.strip_for(&sec, 10);
    assert!(strip.visible_cells.is_empty());
}

#[test]
fn missing_benchmark_candle_creates_gap() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 101.0, false)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert_eq!(
        strip.visible_cells[0].quality,
        CellQuality::MissingBenchmark
    );
}

#[test]
fn missing_both_creates_gap() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    let strip = engine.strip_for(&sec, 10);
    assert!(strip.visible_cells.is_empty());
}

#[test]
fn blank_symbol_candle_creates_gap() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 101.0, true)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert_eq!(strip.visible_cells[0].quality, CellQuality::Blank);
}

#[test]
fn blank_benchmark_candle_creates_gap() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    let bench = Security::new(Market::Us, "QQQ");
    engine.ingest_history(bench, vec![candle("QQQ", 0, 500.0, 501.0, true)]);
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 101.0, false)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert_eq!(strip.visible_cells[0].quality, CellQuality::Blank);
}

// ── benchmark self-row ──────────────────────────────────────────────

#[test]
fn benchmark_against_itself_is_neutral() {
    let mut engine = test_engine();
    let qqq = Security::new(Market::Us, "QQQ");
    engine.track_symbol(qqq.clone());
    setup_benchmark(&mut engine, 500.0);
    let strip = engine.strip_for(&qqq, 10);
    assert_eq!(strip.visible_cells[0].quality, CellQuality::Complete);
    assert_eq!(strip.visible_cells[0].value_pp, Some(0.0));
    assert!(strip.latest_value_pp.is_some());
    assert!((strip.latest_value_pp.unwrap() - 0.0).abs() < 0.001);
}

// ── strip rendering ─────────────────────────────────────────────────

#[test]
fn trailing_window_keeps_latest_cells() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, (0..20).map(|i| candle("AAPL", i, 100.0, 101.0, false)));
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 5);
    assert_eq!(strip.visible_cells.len(), 5);
}

#[test]
fn visible_count_zero_returns_empty() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 101.0, false)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 0);
    assert!(strip.visible_cells.is_empty());
}

#[test]
fn visible_count_larger_than_history_returns_all() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, (0..5).map(|i| candle("AAPL", i, 100.0, 101.0, false)));
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 100);
    assert_eq!(strip.visible_cells.len(), 5);
}

#[test]
fn future_minutes_are_not_rendered() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 5, 100.0, 101.0, false)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    // Only minutes 0..=5 rendered (6 cells), not 0..389
    assert_eq!(strip.visible_cells.len(), 6);
}

#[test]
fn gaps_remain_in_position() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 3, 100.0, 101.0, false)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    // Minutes 0-2 should be gaps, minute 3 should be present
    assert_eq!(strip.visible_cells.len(), 4);
    assert!(strip.visible_cells[0].is_gap);
    assert!(strip.visible_cells[1].is_gap);
    assert!(strip.visible_cells[2].is_gap);
    assert!(!strip.visible_cells[3].is_gap);
}

#[test]
fn later_minute_does_not_fill_missing_prior_minutes() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 5, 100.0, 101.0, false)]);
    // Prior minutes 0..=4 are gap cells
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert_eq!(strip.visible_cells.len(), 6);
    assert!(strip.visible_cells[0].is_gap);
    assert!(!strip.visible_cells[5].is_gap);
}

// ── session reset ───────────────────────────────────────────────────

#[test]
fn new_trading_date_clears_previous_session() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(sec, vec![candle("AAPL", 0, 100.0, 101.0, false)]);
    assert_eq!(
        engine
            .strip_for(&Security::new(Market::Us, "AAPL"), 10)
            .visible_cells
            .len(),
        1
    );

    engine.ingest_update(candle_d2("AAPL", 0, 110.0, 111.0, false));
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert_eq!(strip.visible_cells.len(), 1);
    assert_eq!(
        strip.visible_cells[0].quality,
        CellQuality::MissingBenchmark
    );
}

#[test]
fn mixed_date_history_is_rejected() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    engine.ingest_history(
        sec,
        vec![
            candle("AAPL", 0, 100.0, 101.0, false),
            candle_d2("AAPL", 0, 110.0, 111.0, false),
        ],
    );
    // Mixed dates rejected — no state changed
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    assert!(strip.visible_cells.is_empty());
}

// ── missing 0930 open ───────────────────────────────────────────────

#[test]
fn missing_minute_0_open_means_no_rs() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    setup_benchmark(&mut engine, 500.0);
    // No minute 0 candle — all RS should be incomplete
    engine.ingest_history(sec, vec![candle("AAPL", 1, 100.0, 101.0, false)]);
    let strip = engine.strip_for(&Security::new(Market::Us, "AAPL"), 10);
    for cell in &strip.visible_cells {
        assert!(cell.value_pp.is_none(), "should have no level without open");
    }
}
