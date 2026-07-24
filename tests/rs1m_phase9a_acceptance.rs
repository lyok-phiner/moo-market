//! RS1m Phase 9.A — Functional Correctness Acceptance.
//!
//! Compares production RS1m calculation against an independent reference oracle.

use moo_domain::{OneMinuteBar, RS1mSampleStatus, Symbol, UtcMillis};

const EPSILON: f64 = 1e-12;

fn bar(symbol: &str, open: f64, close: f64, minute_ms: i64) -> OneMinuteBar {
    OneMinuteBar::try_new(
        Symbol::parse(symbol).unwrap(),
        UtcMillis::from_unix_millis(minute_ms),
        "session",
        open,
        open.max(close),
        open.min(close),
        close,
        1,
    )
    .unwrap()
}

fn calc(t_open: f64, t_close: f64, b_open: f64, b_close: f64) -> f64 {
    let t = bar("AAPL", t_open, t_close, 60_000);
    let b = bar("QQQ", b_open, b_close, 60_000);
    moo_domain::calculate_rs1m(&t, &b)
        .unwrap()
        .value
        .unwrap()
        .as_decimal()
}

fn load_expected() -> Vec<(String, f64)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/rs1m/phase9a/reference_values.json");
    let text = std::fs::read_to_string(&path).expect("fixture file");
    let json: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    json["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap().to_string(),
                c["expected"].as_f64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_rising() {
    let e = load_expected();
    let r = calc(100.0, 101.0, 200.0, 201.0);
    assert!((r - e[0].1).abs() < EPSILON);
}
#[test]
fn b_outperformance() {
    let e = load_expected();
    let r = calc(100.0, 101.0, 200.0, 201.0);
    assert!((r - e[1].1).abs() < EPSILON);
}
#[test]
fn c_underperformance() {
    let e = load_expected();
    let r = calc(100.0, 99.7, 200.0, 198.4);
    assert!((r - e[2].1).abs() < EPSILON);
}
#[test]
fn d_equal() {
    let r = calc(100.0, 101.0, 200.0, 202.0);
    assert!(r.abs() < EPSILON);
}
#[test]
fn e_flat_symbol() {
    let r = calc(100.0, 100.0, 200.0, 201.0);
    assert!((r + 0.005).abs() < EPSILON);
}
#[test]
fn f_flat_benchmark() {
    let r = calc(100.0, 101.0, 200.0, 200.0);
    assert!((r - 0.01).abs() < EPSILON);
}

#[test]
fn full_session_minute_count() {
    use moo_domain::{MarketDate, MinuteIndex, SessionCache, SessionId};
    let sid = SessionId::new(MarketDate::new(2024, 1, 2));
    let mut cache = SessionCache::new(sid);
    let aapl = Symbol::parse("AAPL").unwrap();
    let qqq = Symbol::parse("QQQ").unwrap();

    for i in 0..390u16 {
        let minute = MinuteIndex::try_new(i).unwrap();
        let ts = sid.timestamp_for_index(minute);
        let o = 100.0 + f64::from(i) * 0.01;
        let c = 100.5 + f64::from(i) * 0.01;
        let bo = 200.0 + f64::from(i) * 0.01;
        let bc = 200.5 + f64::from(i) * 0.01;
        let b1 = OneMinuteBar::try_new(aapl.clone(), ts, "2024-01-02", o, o.max(c), o.min(c), c, 1)
            .unwrap();
        let b2 = OneMinuteBar::try_new(
            qqq.clone(),
            ts,
            "2024-01-02",
            bo,
            bo.max(bc),
            bo.min(bc),
            bc,
            1,
        )
        .unwrap();
        cache.insert_bar(b1).ok();
        cache.insert_bar(b2).ok();
    }

    let valid = (0..390u16)
        .filter_map(|i| {
            let minute = MinuteIndex::try_new(i).ok()?;
            cache.calculate_minute(&aapl, &qqq, minute).ok()
        })
        .filter(|s| s.status == RS1mSampleStatus::Valid)
        .count();
    assert_eq!(valid, 390);
}

#[test]
fn missing_minute_rejected() {
    let t = bar("AAPL", 100.0, 101.0, 60_000);
    let b = bar("QQQ", 200.0, 201.0, 120_000);
    assert!(moo_domain::calculate_rs1m(&t, &b).is_err());
}

#[test]
fn no_nan_in_accepted_curve() {
    let mut results = Vec::new();
    for i in 0..390u16 {
        let ts = 60_000 + i as i64 * 60_000;
        let t = bar("AAPL", 100.0, 100.0 + f64::from(i) * 0.01, ts);
        let b = bar("QQQ", 200.0, 200.0 + f64::from(i) * 0.01, ts);
        if let Ok(sample) = moo_domain::calculate_rs1m(&t, &b) {
            results.push(sample);
        }
    }
    for sample in &results {
        if sample.status == RS1mSampleStatus::Valid {
            let v = sample.value.unwrap().as_decimal();
            assert!(!v.is_nan());
            assert!(!v.is_infinite());
        }
    }
}

#[test]
fn deterministic() {
    assert_eq!(
        calc(100.0, 101.0, 200.0, 201.0),
        calc(100.0, 101.0, 200.0, 201.0)
    );
}
#[test]
fn default_benchmark_qqq() {
    let r = moo_domain::BenchmarkRegistry::default();
    assert_eq!(r.get_default_benchmark().as_str(), "QQQ");
}
#[test]
fn override_resolves() {
    let mut r = moo_domain::BenchmarkRegistry::default();
    r.set_override("AAPL", "IGV").unwrap();
    assert_eq!(r.resolve("AAPL").unwrap().as_str(), "IGV");
    assert_eq!(r.resolve("MSFT").unwrap().as_str(), "QQQ");
}
