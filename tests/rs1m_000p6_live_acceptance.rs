//! RS1m Phase 000P.6 — Final Production Acceptance: real-data correctness.
//!
//! Uses the REAL OpenD + REAL daemon (MooClient::connect) to fetch the last
//! trading day's K_1M candles for the CUSTOM group symbols and the benchmark
//! US.QQQ, feeds them through the production runtime (`hydrate_historical`
//! + the production `candle_to_one_minute_bar` conversion), and verifies the
//!   stored RS1m samples against the frozen RS1m-v1 formula:
//!
//! ```text
//! RS1m = (tracked_close/tracked_open - 1) - (benchmark_close/benchmark_open - 1)
//! ```
//!
//! The oracle is computed independently from the raw candle OHLC strings, so
//! a bug in the bar conversion, the aggregator, or the formula is exposed.
//!
//! Gated: runs only when `MOO_LIVE_ACCEPTANCE=1` (a live daemon + OpenD must
//! be reachable). Skipped otherwise so the normal suite never depends on the
//! live environment.

use std::{collections::HashMap, sync::Arc, time::Duration};

use moo::{
    app::runtime::{hydration::candle_to_one_minute_bar, RSPipelineRuntime},
    CandleView, KlinePeriod, Market, MooClient, MooConfig, Security,
};
use moo_daemon_core::daemon::service::DaemonService;
use moo_domain::{MarketDate, SessionId, Symbol};

const TOLERANCE: f64 = 1e-9;

fn sym(code: &str) -> Security {
    Security::new(Market::Us, code)
}

fn candle_minute(candle: &CandleView) -> u16 {
    // "2026-07-31 09:30:00" -> 0 via the production slot mapping; replicate
    // the minute-of-session by counting 09:30..HH:MM as the slot index.
    let time = &candle.time;
    let hhmm = &time[11..16];
    let (h, m) = (
        hhmm[0..2].parse::<u16>().unwrap(),
        hhmm[3..5].parse::<u16>().unwrap(),
    );
    (h * 60 + m).saturating_sub(9 * 60 + 30)
}

/// Independent oracle: RS1m-v1 from raw candle OHLC strings.
fn oracle(tracked: &CandleView, benchmark: &CandleView) -> f64 {
    let t_open = tracked.open.parse::<f64>().unwrap();
    let t_close = tracked.close.parse::<f64>().unwrap();
    let b_open = benchmark.open.parse::<f64>().unwrap();
    let b_close = benchmark.close.parse::<f64>().unwrap();
    (t_close / t_open - 1.0) - (b_close / b_open - 1.0)
}

#[tokio::test]
async fn real_market_rs1m_samples_match_frozen_formula() {
    if std::env::var("MOO_LIVE_ACCEPTANCE").as_deref() != Ok("1") {
        eprintln!("skipping: set MOO_LIVE_ACCEPTANCE=1 with a live daemon + OpenD");
        return;
    }
    let client = Arc::new(
        MooClient::connect(MooConfig::default())
            .await
            .expect("OpenD must be reachable (127.0.0.1:11111)"),
    );
    client
        .init_connect()
        .await
        .expect("OpenD InitConnect handshake (same as the daemon supervisor)");
    let service = Arc::new(DaemonService::with_quote_client(
        client,
        std::env::temp_dir(),
        Duration::from_secs(60),
    ));

    let symbols = ["GTLB", "HOOD", "NOW", "ORCL", "PATH", "PYPL"];
    let benchmark = "QQQ";

    let bench_view = service
        .candles_view(sym(benchmark), KlinePeriod::Min1, 390)
        .await;
    eprintln!(
        "benchmark view status: {:?} items: {}",
        bench_view.status,
        bench_view.items.len()
    );
    assert!(
        !bench_view.items.is_empty(),
        "benchmark candles empty — status {:?} (the live environment must serve the last trading day)",
        bench_view.status
    );
    let first = &bench_view.items[0].time;
    let (y, mo, d) = (
        first[0..4].parse::<i32>().unwrap(),
        first[5..7].parse::<u8>().unwrap(),
        first[8..10].parse::<u8>().unwrap(),
    );
    let session = SessionId::new(MarketDate::new(y, mo, d));
    let bench_sym = Symbol::parse_qualified("US.QQQ").unwrap();

    let mut total_verified = 0usize;
    let mut max_abs_diff = 0.0f64;

    for code in symbols {
        let tracked_view = service
            .candles_view(sym(code), KlinePeriod::Min1, 390)
            .await;
        assert!(
            !tracked_view.items.is_empty(),
            "tracked candles empty for US.{code}"
        );
        let tracked = Symbol::parse_qualified(format!("US.{code}")).unwrap();

        // Production conversion path (cross-session/outside-session rejected).
        let tracked_bars: Vec<_> = tracked_view
            .items
            .iter()
            .filter_map(|c| {
                candle_to_one_minute_bar(&sym(code), c, session)
                    .ok()
                    .map(|(b, _)| b)
            })
            .collect();
        let bench_bars: Vec<_> = bench_view
            .items
            .iter()
            .filter_map(|c| {
                candle_to_one_minute_bar(&sym(benchmark), c, session)
                    .ok()
                    .map(|(b, _)| b)
            })
            .collect();
        assert!(
            !tracked_bars.is_empty() && !bench_bars.is_empty(),
            "production conversion rejected everything for US.{code}"
        );

        let mut runtime = RSPipelineRuntime::new();
        runtime
            .add_tracked_symbol(tracked.clone(), bench_sym.clone())
            .unwrap();
        runtime.start_session(session);
        let computed = runtime.hydrate_historical(&tracked, &bench_sym, &tracked_bars, &bench_bars);
        assert!(computed > 0, "no RS1m minutes computed for US.{code}");
        let snap = runtime.snapshot(&tracked).expect("snapshot");
        assert!(snap.valid_count > 0);

        // Index raw candles by session minute.
        let tracked_by_minute: HashMap<u16, &CandleView> = tracked_view
            .items
            .iter()
            .map(|c| (candle_minute(c), c))
            .collect();
        let bench_by_minute: HashMap<u16, &CandleView> = bench_view
            .items
            .iter()
            .map(|c| (candle_minute(c), c))
            .collect();

        let mut verified = 0usize;
        for (minute, sample) in snap.samples().iter().enumerate() {
            let Some(sample) = sample else { continue };
            let Some(value) = sample.value else { continue };
            let (Some(tc), Some(bc)) = (
                tracked_by_minute.get(&(minute as u16)),
                bench_by_minute.get(&(minute as u16)),
            ) else {
                continue;
            };
            let expected = oracle(tc, bc);
            let actual = value.as_decimal();
            let diff = (actual - expected).abs();
            assert!(
                diff <= TOLERANCE,
                "US.{code} minute {minute}: actual {actual:.12} vs frozen formula {expected:.12} (diff {diff:.12})"
            );
            max_abs_diff = max_abs_diff.max(diff);
            verified += 1;
        }
        assert!(
            verified >= 30,
            "US.{code}: expected >= 30 verified minutes, got {verified}"
        );
        total_verified += verified;
        eprintln!("US.{code}: verified {verified} minutes, max_abs_diff {max_abs_diff:.3e}");
    }

    assert!(total_verified >= 30 * symbols.len());
    eprintln!(
        "PASS: {total_verified} real market minutes verified across {} symbols; max |diff| {max_abs_diff:.3e}",
        symbols.len()
    );
}
/// 000P.6 diagnostic acceptance: every listed failure condition must be
/// explainable by a production trace/diagnostic (locked at source level so the
/// diagnostic surface cannot silently shrink).
#[test]
fn diagnostics_exist_for_all_acceptance_conditions() {
    let files = [
        "src/app/runtime/rs_trace.rs",
        "src/app/runtime/engine.rs",
        "src/app/runtime/pipeline.rs",
        "src/app/runtime/hydration.rs",
        "crates/moo-tui-core/src/tui/app.rs",
        "crates/moo-tui-core/src/tui/app_rs_pipeline.rs",
        "crates/moo-tui-core/src/tui/app_event_loop.rs",
        "crates/moo-tui-core/src/tui/startup.rs",
        "crates/moo-tui-core/src/tui/watchlist_charts/panel.rs",
    ];
    let all: String = files
        .iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect::<Vec<_>>()
        .join("\n");
    let conditions: &[(&str, &str)] = &[
        ("no tracked events", "tracked_events_total"),
        ("no benchmark events", "benchmark_events_total"),
        ("missing minute pair", "pair_waiting"),
        ("invalid sample", "candles_rejected"),
        ("missing historical candles", "hydrate_fetch_failed"),
        ("missing historical candles empty", "candles_received"),
        ("empty snapshot", "snapshot_exists"),
        ("empty render model", "rs_intraday_render_model"),
        ("renderer fallback", "fallback"),
        ("reconnect state", "membership"),
        ("active watchlist group", "WATCHLIST_SOURCE_STAGE"),
    ];
    for (label, needle) in conditions {
        assert!(
            all.contains(needle),
            "diagnostic for {label} (needle {needle:?}) must exist in production code"
        );
    }
}
