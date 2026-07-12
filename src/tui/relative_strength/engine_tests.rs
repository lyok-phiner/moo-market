use super::*;
use crate::Market;

fn default_config() -> RelativeStrengthConfig {
    RelativeStrengthConfig::default()
}

fn test_engine() -> RelativeStrengthEngine {
    RelativeStrengthEngine::new(default_config())
}

fn bench_ingest(engine: &mut RelativeStrengthEngine, time: &str, open: &str, price: &str) {
    let bench = engine.benchmark.clone();
    engine.ingest_quote(&bench, time, open, price);
}

fn tick(engine: &mut RelativeStrengthEngine, minute_index: u16) {
    let session = SessionMinute {
        trading_date: TradingDate {
            year: 2026,
            month: 7,
            day: 10,
        },
        minute_index,
    };
    engine.on_tick(session);
}

#[test]
fn track_and_untrack_isolated() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    assert!(engine.symbols.contains_key(&sec));
    engine.untrack_symbol(&sec);
    assert!(!engine.symbols.contains_key(&sec));
}

#[test]
fn benchmark_row_is_neutral() {
    let mut engine = test_engine();
    let spy = Security::new(Market::Us, "SPY");
    engine.track_symbol(spy.clone());
    engine.ingest_quote(&spy, "2026-07-10 09:35:00", "500.00", "505.00");
    let strip = engine.strip_for(&spy, 10);
    assert!(strip.latest_value_pp.is_some());
    assert!((strip.latest_value_pp.unwrap() - 0.0).abs() < 0.001);
}

#[test]
fn full_security_identity_is_used() {
    let mut engine = test_engine();
    let us_aapl = Security::new(Market::Us, "AAPL");
    let hk_aapl = Security::new(Market::Hk, "AAPL");
    engine.track_symbol(us_aapl.clone());
    engine.track_symbol(hk_aapl.clone());
    assert_eq!(engine.symbols.len(), 2);
}

#[test]
fn history_is_bounded_to_390() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    tick(&mut engine, 389);
    assert!(engine.symbols.get(&sec).unwrap().completed.len() <= 390);
}

#[test]
fn new_trading_date_resets_state() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    tick(&mut engine, 10);
    assert!(!engine.symbols.get(&sec).unwrap().completed.is_empty());
    engine.ingest_quote(&sec, "2026-07-11 09:35:00", "210.00", "215.00");
    bench_ingest(&mut engine, "2026-07-11 09:35:00", "505.00", "510.00");
    assert!(engine.symbols.get(&sec).unwrap().completed.is_empty());
}

#[test]
fn symbol_before_benchmark_recomputes_provisional() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    assert!(engine.symbols.get(&sec).unwrap().provisional_cell.is_none());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    assert!(engine.symbols.get(&sec).unwrap().provisional_cell.is_some());
}

#[test]
fn benchmark_before_symbol_recomputes_provisional() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    assert!(engine.symbols.get(&sec).unwrap().provisional_cell.is_none());
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    assert!(engine.symbols.get(&sec).unwrap().provisional_cell.is_some());
}

#[test]
fn benchmark_update_recomputes_provisional() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    let first = engine.symbols.get(&sec).unwrap().provisional_cell.clone();
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "510.00");
    let second = engine.symbols.get(&sec).unwrap().provisional_cell.clone();
    assert!(first != second);
}

#[test]
fn completed_cell_does_not_change_after_late_event() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    tick(&mut engine, 10);
    let cell_before = engine
        .symbols
        .get(&sec)
        .unwrap()
        .completed
        .iter()
        .next()
        .cloned();
    engine.ingest_quote(&sec, "2026-07-10 09:30:01", "200.00", "220.00");
    let cell_after = engine
        .symbols
        .get(&sec)
        .unwrap()
        .completed
        .iter()
        .next()
        .cloned();
    assert_eq!(
        cell_before.and_then(|c| c.value_pp),
        cell_after.and_then(|c| c.value_pp)
    );
}

#[test]
fn tick_is_only_completion_authority() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    assert!(engine.symbols.get(&sec).unwrap().completed.is_empty());
    tick(&mut engine, 10);
    assert!(!engine.symbols.get(&sec).unwrap().completed.is_empty());
}

#[test]
fn tick_finalizes_multiple_elapsed_minutes() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    tick(&mut engine, 15);
    assert_eq!(engine.symbols.get(&sec).unwrap().completed.len(), 15);
}

#[test]
fn future_minutes_not_created() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    tick(&mut engine, 5);
    assert_eq!(engine.symbols.get(&sec).unwrap().completed.len(), 5);
}

#[test]
fn missing_benchmark_creates_gap_cell() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    tick(&mut engine, 10);
    let state = engine.symbols.get(&sec).unwrap();
    assert!(state
        .completed
        .iter()
        .all(|c| c.quality != CellQuality::Complete));
}

#[test]
fn missing_symbol_creates_gap_cell() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    tick(&mut engine, 10);
    let state = engine.symbols.get(&sec).unwrap();
    assert!(state
        .completed
        .iter()
        .all(|c| c.quality == CellQuality::MissingSymbol));
}

#[test]
fn strip_returns_trailing_window() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    tick(&mut engine, 20);
    let strip = engine.strip_for(&sec, 5);
    assert!(strip.visible_cells.len() <= 5);
}

#[test]
fn strip_returns_empty_for_new_symbol() {
    let engine = test_engine();
    let strip = engine.strip_for(&Security::new(Market::Us, "NEW"), 10);
    assert!(strip.visible_cells.is_empty());
}

#[test]
fn frozen_after_last_minute() {
    let mut engine = test_engine();
    let sec = Security::new(Market::Us, "AAPL");
    engine.track_symbol(sec.clone());
    bench_ingest(&mut engine, "2026-07-10 09:35:00", "500.00", "505.00");
    engine.ingest_quote(&sec, "2026-07-10 09:35:00", "200.00", "210.00");
    tick(&mut engine, 389);
    assert!(engine.frozen);
}

#[test]
fn parse_price_valid() {
    assert_eq!(parse_price("100.50"), Some(100.50));
    assert_eq!(parse_price("  100.50  "), Some(100.50));
    assert_eq!(parse_price("0.00"), Some(0.0));
    assert_eq!(parse_price("-"), None);
    assert_eq!(parse_price("--"), None);
    assert_eq!(parse_price(""), None);
    assert_eq!(parse_price("abc"), None);
}
