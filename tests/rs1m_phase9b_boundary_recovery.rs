//! RS1m Phase 9.B — Boundary and Recovery Acceptance.

use moo_domain::{
    DomainError, InsertOutcome, MarketDate, MinuteIndex, OneMinuteBar, RS1mSampleStatus, Rs1mValue,
    SessionCache, SessionId, Symbol, UtcMillis,
};

const MS: i64 = 60_000;

fn tbar(symbol: &str, open: f64, high: f64, low: f64, close: f64, ts: i64) -> OneMinuteBar {
    OneMinuteBar::try_new(
        Symbol::parse(symbol).unwrap(),
        UtcMillis::from_unix_millis(ts),
        "2024-01-02",
        open,
        high,
        low,
        close,
        1,
    )
    .unwrap()
}

fn sid() -> (SessionId, SessionCache) {
    let s = SessionId::new(MarketDate::new(2024, 1, 2));
    (s, SessionCache::new(s))
}

// ── Duplicate acceptance ──────────────────────────────────────────

#[test]
fn duplicate_identical_bar_is_idempotent() {
    let (sid, mut cache) = sid();
    let b = tbar(
        "AAPL",
        100.0,
        101.0,
        99.0,
        100.5,
        sid.timestamp_for_index(MinuteIndex::try_new(0).unwrap())
            .as_unix_millis(),
    );
    assert_eq!(
        cache.insert_bar(b.clone()).unwrap(),
        InsertOutcome::Inserted
    );
    assert_eq!(cache.insert_bar(b).unwrap(), InsertOutcome::Unchanged);
}

#[test]
fn duplicate_bar_with_changed_close_replaces() {
    let (sid, mut cache) = sid();
    let m0 = MinuteIndex::try_new(0).unwrap();
    let ts = sid.timestamp_for_index(m0).as_unix_millis();
    let b1 = tbar("AAPL", 100.0, 101.0, 99.0, 100.5, ts);
    let b2 = tbar("AAPL", 100.0, 101.0, 99.0, 101.0, ts);
    assert_eq!(cache.insert_bar(b1).unwrap(), InsertOutcome::Inserted);
    assert_eq!(cache.insert_bar(b2).unwrap(), InsertOutcome::Replaced);
}

// ── Missing data acceptance ───────────────────────────────────────

#[test]
fn missing_symbol_minute_returns_none() {
    let (_, cache) = sid();
    assert!(cache
        .bar(
            &Symbol::parse("UNKNOWN").unwrap(),
            MinuteIndex::try_new(0).unwrap()
        )
        .is_none());
}

#[test]
fn missing_benchmark_produces_missing_status() {
    let (sid, mut cache) = sid();
    let m0 = MinuteIndex::try_new(0).unwrap();
    let ts = sid.timestamp_for_index(m0).as_unix_millis();
    cache
        .insert_bar(tbar("AAPL", 100.0, 101.0, 99.0, 100.5, ts))
        .unwrap();
    let sample = cache
        .calculate_minute(
            &Symbol::parse("AAPL").unwrap(),
            &Symbol::parse("QQQ").unwrap(),
            m0,
        )
        .unwrap();
    assert_eq!(sample.status, RS1mSampleStatus::MissingBenchmarkBar);
    assert!(sample.value.is_none());
}

#[test]
fn both_missing_produces_missing_both() {
    let (_, mut cache) = sid();
    let m0 = MinuteIndex::try_new(0).unwrap();
    let sample = cache
        .calculate_minute(
            &Symbol::parse("AAPL").unwrap(),
            &Symbol::parse("QQQ").unwrap(),
            m0,
        )
        .unwrap();
    assert_eq!(sample.status, RS1mSampleStatus::MissingBothBars);
}

#[test]
fn multiple_consecutive_missing_minutes_produce_gaps() {
    let (sid, mut cache) = sid();
    let aapl = Symbol::parse("AAPL").unwrap();
    let qqq = Symbol::parse("QQQ").unwrap();
    for &i in &[0u16, 10] {
        let m = MinuteIndex::try_new(i).unwrap();
        let ts = sid.timestamp_for_index(m).as_unix_millis();
        cache
            .insert_bar(tbar("AAPL", 100.0, 101.0, 99.0, 100.5, ts))
            .unwrap();
        cache
            .insert_bar(tbar("QQQ", 200.0, 201.0, 199.0, 200.5, ts))
            .unwrap();
    }
    let s = cache
        .calculate_minute(&aapl, &qqq, MinuteIndex::try_new(1).unwrap())
        .unwrap();
    assert_eq!(s.status, RS1mSampleStatus::MissingBothBars);
}

// ── Late data acceptance ──────────────────────────────────────────

#[test]
fn late_benchmark_bar_triggers_recalculation() {
    let (sid, mut cache) = sid();
    let m0 = MinuteIndex::try_new(0).unwrap();
    let ts = sid.timestamp_for_index(m0).as_unix_millis();
    let aapl = Symbol::parse("AAPL").unwrap();
    let qqq = Symbol::parse("QQQ").unwrap();
    cache
        .insert_bar(tbar("AAPL", 100.0, 101.0, 99.0, 101.0, ts))
        .unwrap();
    let s1 = cache.calculate_minute(&aapl, &qqq, m0).unwrap();
    assert_eq!(s1.status, RS1mSampleStatus::MissingBenchmarkBar);
    cache
        .insert_bar(tbar("QQQ", 200.0, 201.0, 199.0, 201.0, ts))
        .unwrap();
    let s2 = cache.calculate_minute(&aapl, &qqq, m0).unwrap();
    assert_eq!(s2.status, RS1mSampleStatus::Valid);
    assert!(s2.value.unwrap().as_decimal().is_finite());
}

// ── Timestamp mismatch ────────────────────────────────────────────

#[test]
fn mismatched_timestamps_rejected() {
    let t = tbar("AAPL", 100.0, 101.0, 99.0, 100.5, MS);
    let b = tbar("QQQ", 200.0, 201.0, 199.0, 200.5, MS * 2);
    let r = moo_domain::calculate_rs1m(&t, &b);
    assert!(matches!(r, Err(DomainError::MismatchedMinute { .. })));
}

#[test]
fn out_of_session_timestamp_rejected() {
    let (_, mut cache) = sid();
    let pre_open = UtcMillis::from_unix_millis(1704205740000);
    let b = OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        pre_open,
        "2024-01-02",
        100.0,
        101.0,
        99.0,
        100.5,
        1,
    )
    .unwrap();
    assert!(cache.insert_bar(b).is_err());
}

// ── Invalid input acceptance ──────────────────────────────────────

#[test]
fn nan_price_rejected() {
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(MS),
        "s",
        f64::NAN,
        101.0,
        99.0,
        100.5,
        1
    )
    .is_err());
}
#[test]
fn infinity_price_rejected() {
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(MS),
        "s",
        100.0,
        f64::INFINITY,
        99.0,
        100.5,
        1
    )
    .is_err());
}
#[test]
fn negative_volume_rejected() {
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(MS),
        "s",
        100.0,
        101.0,
        99.0,
        100.5,
        -1
    )
    .is_err());
}
#[test]
fn zero_price_rejected() {
    assert!(OneMinuteBar::try_new(
        Symbol::parse("AAPL").unwrap(),
        UtcMillis::from_unix_millis(MS),
        "s",
        0.0,
        101.0,
        0.0,
        100.5,
        1
    )
    .is_err());
}

#[test]
fn same_symbol_tracked_and_benchmark_rejected() {
    let t = tbar("AAPL", 100.0, 101.0, 99.0, 100.5, MS);
    let b = tbar("AAPL", 100.0, 101.0, 99.0, 100.5, MS);
    assert!(matches!(
        moo_domain::calculate_rs1m(&t, &b),
        Err(DomainError::SameTrackedAndBenchmarkSymbol { .. })
    ));
}

// ── Session reset and isolation ───────────────────────────────────

#[test]
fn reset_clears_session_state() {
    let (sid, mut cache) = sid();
    let m0 = MinuteIndex::try_new(0).unwrap();
    let ts = sid.timestamp_for_index(m0).as_unix_millis();
    cache
        .insert_bar(tbar("AAPL", 100.0, 101.0, 99.0, 100.5, ts))
        .unwrap();
    let sid2 = SessionId::new(MarketDate::new(2024, 1, 3));
    let cache2 = SessionCache::new(sid2);
    assert!(cache2.bar(&Symbol::parse("AAPL").unwrap(), m0).is_none());
}

#[test]
fn previous_session_late_bar_rejected() {
    let (sid1, mut cache1) = sid();
    let sid2 = SessionId::new(MarketDate::new(2024, 1, 3));
    let m0 = MinuteIndex::try_new(0).unwrap();
    let ts1 = sid1.timestamp_for_index(m0).as_unix_millis();
    let ts2 = sid2.timestamp_for_index(m0).as_unix_millis();
    cache1
        .insert_bar(tbar("AAPL", 100.0, 101.0, 99.0, 100.5, ts1))
        .unwrap();
    assert!(cache1
        .insert_bar(tbar("AAPL", 100.0, 101.0, 99.0, 100.5, ts2))
        .is_err());
}

// ── Symbol and benchmark isolation ─────────────────────────────────

#[test]
fn failing_symbol_does_not_affect_other_symbols() {
    let (sid, mut cache) = sid();
    let m0 = MinuteIndex::try_new(0).unwrap();
    let ts = sid.timestamp_for_index(m0).as_unix_millis();
    cache
        .insert_bar(tbar("AAPL", 100.0, 101.0, 99.0, 100.5, ts))
        .unwrap();
    cache
        .insert_bar(tbar("QQQ", 200.0, 201.0, 199.0, 200.5, ts))
        .unwrap();
    let aapl = Symbol::parse("AAPL").unwrap();
    let msft = Symbol::parse("MSFT").unwrap();
    let qqq = Symbol::parse("QQQ").unwrap();
    assert_eq!(
        cache.calculate_minute(&aapl, &qqq, m0).unwrap().status,
        RS1mSampleStatus::Valid
    );
    assert_eq!(
        cache.calculate_minute(&msft, &qqq, m0).unwrap().status,
        RS1mSampleStatus::MissingTrackedBar
    );
}

// ── Query ordering ────────────────────────────────────────────────

#[test]
fn query_order_is_chronological() {
    use moo::rs_store::RSStore;
    let (sid, mut cache) = sid();
    let aapl = Symbol::parse("AAPL").unwrap();
    let qqq = Symbol::parse("QQQ").unwrap();
    for &i in &[2u16, 0, 1] {
        let m = MinuteIndex::try_new(i).unwrap();
        let ts = sid.timestamp_for_index(m).as_unix_millis();
        let c = 100.5 + f64::from(i);
        let bc = 200.5 + f64::from(i);
        cache
            .insert_bar(tbar("AAPL", 100.0, 100.0f64.max(c), 99.0, c, ts))
            .unwrap();
        cache
            .insert_bar(tbar("QQQ", 200.0, 200.0f64.max(bc), 199.0, bc, ts))
            .unwrap();
    }
    for i in 0..3u16 {
        let _ = cache
            .calculate_minute(&aapl, &qqq, MinuteIndex::try_new(i).unwrap())
            .unwrap();
    }
    let mut store = RSStore::new();
    for i in 0..3u16 {
        let m = MinuteIndex::try_new(i).unwrap();
        store.insert_sample(aapl.clone(), m, cache.sample(&aapl, m).unwrap().clone());
    }
    let vals: Vec<_> = store
        .series(&aapl)
        .unwrap()
        .iter_present()
        .map(|(idx, _)| idx.value())
        .collect();
    assert_eq!(vals, vec![0, 1, 2]);
}

// ── NaN/infinity ──────────────────────────────────────────────────

#[test]
fn rs1m_value_rejects_non_finite() {
    assert!(Rs1mValue::try_new(f64::NAN).is_err());
    assert!(Rs1mValue::try_new(f64::INFINITY).is_err());
    assert!(Rs1mValue::try_new(f64::NEG_INFINITY).is_err());
}
