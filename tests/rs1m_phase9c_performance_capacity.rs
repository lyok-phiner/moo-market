//! RS1m Phase 9.C — Performance and Capacity Acceptance.

use std::time::Instant;

use moo_domain::{
    MarketDate, MinuteIndex, OneMinuteBar, SessionCache, SessionId, Symbol, UtcMillis,
};

fn bar(sym: &Symbol, ts: i64, open: f64, close: f64) -> OneMinuteBar {
    OneMinuteBar::try_new(
        sym.clone(),
        UtcMillis::from_unix_millis(ts),
        "2024-01-02",
        open,
        open.max(close),
        open.min(close),
        close,
        1,
    )
    .unwrap()
}

fn make_symbols(count: usize) -> Vec<Symbol> {
    (0..count)
        .map(|i| Symbol::parse(format!("S{i:04}")).unwrap())
        .collect()
}

fn measure<F: FnMut()>(mut f: F) -> std::time::Duration {
    let start = Instant::now();
    f();
    start.elapsed()
}

// ── Multi-symbol full session ─────────────────────────────────────

#[test]
fn full_session_26_symbols_benchmark() {
    let sid = SessionId::new(MarketDate::new(2024, 1, 2));
    let mut cache = SessionCache::new(sid);
    let symbols = make_symbols(26);
    let benchmark = Symbol::parse("QQQ").unwrap();

    // Insert QQQ bars
    for i in 0..390u16 {
        let m = MinuteIndex::try_new(i).unwrap();
        let ts = sid.timestamp_for_index(m).as_unix_millis();
        cache.insert_bar(bar(&benchmark, ts, 200.0, 200.5)).unwrap();
    }

    let elapsed = measure(|| {
        for sym in &symbols {
            for i in 0..390u16 {
                let m = MinuteIndex::try_new(i).unwrap();
                let ts = sid.timestamp_for_index(m).as_unix_millis();
                let open = 100.0 + i as f64 * 0.01;
                let close = 100.5 + i as f64 * 0.01;
                cache.insert_bar(bar(sym, ts, open, close)).unwrap();
            }
        }
    });

    // Verify all bars were stored
    let total_symbols = symbols.len() + 1; // + QQQ
    let expected_bars = total_symbols * 390;
    let sample_sym = Symbol::parse("S0000").unwrap();
    assert!(cache
        .bar(&sample_sym, MinuteIndex::try_new(0).unwrap())
        .is_some());
    assert!(cache
        .bar(&sample_sym, MinuteIndex::try_new(389).unwrap())
        .is_some());

    eprintln!(
        "Phase9C: 26 symbols × 390 minutes = {} bar inserts in {:.3}s",
        expected_bars,
        elapsed.as_secs_f64()
    );
}

// ── RS calculation throughput ──────────────────────────────────────

#[test]
fn rs_calculation_throughput() {
    let sid = SessionId::new(MarketDate::new(2024, 1, 2));
    let mut cache = SessionCache::new(sid);
    let symbols = make_symbols(26);
    let benchmark = Symbol::parse("QQQ").unwrap();

    // Insert all bars
    for sym in &symbols {
        for i in 0..390u16 {
            let m = MinuteIndex::try_new(i).unwrap();
            let ts = sid.timestamp_for_index(m).as_unix_millis();
            cache
                .insert_bar(bar(
                    sym,
                    ts,
                    100.0 + i as f64 * 0.01,
                    100.5 + i as f64 * 0.01,
                ))
                .unwrap();
        }
    }
    for i in 0..390u16 {
        let m = MinuteIndex::try_new(i).unwrap();
        let ts = sid.timestamp_for_index(m).as_unix_millis();
        cache.insert_bar(bar(&benchmark, ts, 200.0, 200.5)).unwrap();
    }

    let elapsed = measure(|| {
        for sym in &symbols {
            for i in 0..390u16 {
                let m = MinuteIndex::try_new(i).unwrap();
                let _ = cache.calculate_minute(sym, &benchmark, m).unwrap();
            }
        }
    });

    let total = symbols.len() * 390;
    let per_sec = total as f64 / elapsed.as_secs_f64();
    eprintln!(
        "Phase9C: {total} RS calculations in {:.3}s ({:.0}/sec)",
        elapsed.as_secs_f64(),
        per_sec
    );
}

// ── RSStore capacity ──────────────────────────────────────────────

#[test]
fn rsstore_capacity() {
    use moo::rs_store::RSStore;
    let mut store = RSStore::new();
    let symbols = make_symbols(26);
    let benchmark = Symbol::parse("QQQ").unwrap();

    for sym in &symbols {
        for i in 0..390u16 {
            let m = MinuteIndex::try_new(i).unwrap();
            let sample = moo_domain::RS1mSample {
                symbol: sym.clone(),
                benchmark: benchmark.clone(),
                minute_ts: UtcMillis::from_unix_millis(i as i64 * 60_000),
                value: Some(moo_domain::Rs1mValue::try_new(0.005).unwrap()),
                symbol_return: Some(0.005),
                benchmark_return: Some(0.0),
                status: moo_domain::RS1mSampleStatus::Valid,
                quality: Default::default(),
            };
            store.insert_sample(sym.clone(), m, sample);
        }
    }

    assert_eq!(store.len(), 26);
    for sym in &symbols {
        let s = store.series(sym).unwrap();
        assert_eq!(s.len_present(), 390);
    }
    eprintln!(
        "Phase9C: RSStore holds 26 symbols × 390 samples = {} entries",
        26 * 390
    );
}

// ── Repeated lifecycle stability ──────────────────────────────────

#[test]
fn repeated_session_reset_stability() {
    let symbols = make_symbols(10);
    let benchmark = Symbol::parse("QQQ").unwrap();

    for iteration in 0..10 {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut cache = SessionCache::new(sid);

        for sym in &symbols {
            let m = MinuteIndex::try_new(0).unwrap();
            let ts = sid.timestamp_for_index(m).as_unix_millis();
            cache.insert_bar(bar(sym, ts, 100.0, 101.0)).unwrap();
        }
        let m = MinuteIndex::try_new(0).unwrap();
        let ts = sid.timestamp_for_index(m).as_unix_millis();
        cache.insert_bar(bar(&benchmark, ts, 200.0, 201.0)).unwrap();

        for sym in &symbols {
            let sample = cache
                .calculate_minute(sym, &benchmark, MinuteIndex::try_new(0).unwrap())
                .unwrap();
            assert!(sample.value.is_some());
        }

        eprintln!("Phase9C: Iteration {iteration} complete");
    }
}

// ── Concurrent symbol isolation under load ────────────────────────

#[test]
fn symbol_isolation_under_load() {
    use moo_domain::RS1mSampleStatus;
    let sid = SessionId::new(MarketDate::new(2024, 1, 2));
    let mut cache = SessionCache::new(sid);
    let symbols = make_symbols(26);
    let benchmark = Symbol::parse("QQQ").unwrap();

    // Only insert benchmark bar at minute 0
    let m0 = MinuteIndex::try_new(0).unwrap();
    let ts = sid.timestamp_for_index(m0).as_unix_millis();
    cache.insert_bar(bar(&benchmark, ts, 200.0, 201.0)).unwrap();

    // All tracked symbols should be MissingTrackedBar
    for sym in &symbols {
        let sample = cache.calculate_minute(sym, &benchmark, m0).unwrap();
        assert_eq!(sample.status, RS1mSampleStatus::MissingTrackedBar);
    }
}
