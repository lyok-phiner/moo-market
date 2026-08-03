//! RS1m Phase 000P.5 — Performance Stabilization and Custom Watchlist Group
//! Restoration.
//!
//! Locks the performance contracts:
//!
//! 1. K_1M history requests must not burst past OpenD's documented 60-per-30s
//!    window (the daemon's `QuoteGetCandles` policy was `Unlimited`; the
//!    startup burst of RS hydration + price timeline baselines was rejected by
//!    the server — live evidence: `GetCandlesView cache miss fetch failed ...
//!    Maximum 60 times per 30 seconds`, leaving the RS chain empty).
//! 2. Date-candidate generation must skip weekends (a Saturday/Sunday request
//!    is a guaranteed-empty RPC that only wastes the 60/30s budget).
//! 3. Identical historical hydration must not bump the store revision (no
//!    rerender/reraster churn when the TUI re-hydrates unchanged data).

use std::time::Duration;

use moo::{
    app::runtime::RSPipelineRuntime,
    opend::{OpendRateLimitConfig, OpendRateLimitKey, OpendRateLimitManager, RateLimitMode},
    timeline_normalization::{date_candidates, TimelineClock, TimelineDateSelection},
};
use moo_domain::{MarketDate, MinuteIndex, OneMinuteBar, SessionId, Symbol};

// ──────────────────────────────────────────────
// 1. Weekday-first date candidates (failing first:
//    pre-change candidates included weekends newest-first).
// ──────────────────────────────────────────────

#[derive(Clone)]
struct FakeClock(chrono::DateTime<chrono::Utc>);

impl TimelineClock for FakeClock {
    fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
        self.0
    }
}

#[test]
fn latest_candidates_skip_weekends_and_are_newest_first() {
    // 2026-08-02 is a Sunday; the last trading day is Friday 2026-07-31.
    let clock = FakeClock(chrono::TimeZone::from_utc_datetime(
        &chrono::Utc,
        &chrono::NaiveDate::from_ymd_opt(2026, 8, 2)
            .unwrap()
            .and_hms_opt(2, 0, 0)
            .unwrap(),
    ));
    let seq = date_candidates(TimelineDateSelection::Latest, &clock);
    assert_eq!(
        seq.candidates[0],
        chrono::NaiveDate::from_ymd_opt(2026, 7, 31).unwrap()
    );
    for candidate in &seq.candidates {
        let weekday = candidate
            .format("%w")
            .to_string()
            .parse::<u32>()
            .expect("weekday digit");
        let weekday = if weekday == 0 { 6 } else { weekday - 1 }; // Sun->6
        assert!(
            weekday < 5,
            "candidate {candidate} is a weekend; weekend requests are guaranteed-empty RPCs"
        );
    }
}

// ──────────────────────────────────────────────
// 2. History K-line rate limit (failing first:
//    `QuoteGetCandles` policy was `Unlimited`).
// ──────────────────────────────────────────────

#[test]
fn history_kline_rate_policy_is_fixed_window_matching_server() {
    let manager = OpendRateLimitManager::new(OpendRateLimitConfig::default()).unwrap();
    match manager.policy_for(&OpendRateLimitKey::QuoteGetCandles) {
        moo::opend::RateLimitPolicy::FixedWindow {
            capacity,
            window,
            burst_capacity,
        } => {
            // OpenD documents "Maximum 60 times per 30 seconds".
            assert_eq!(capacity, 60);
            assert_eq!(window, Duration::from_secs(30));
            assert_eq!(burst_capacity, 60);
        }
        other => panic!("QuoteGetCandles must be a fixed-window policy, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn rate_limited_history_burst_respects_server_window() {
    let config = OpendRateLimitConfig {
        mode: RateLimitMode::Burst,
        ..Default::default()
    };
    let manager = OpendRateLimitManager::new(config).unwrap();
    // The 60/30s policy: the first 60 requests burst immediately; the 61st
    // must wait for the window (failing first: Unlimited → never waited).
    let mut waited = Vec::new();
    for _ in 0..61 {
        let decision = manager
            .wait_for(OpendRateLimitKey::QuoteGetCandles)
            .await
            .unwrap();
        waited.push(decision.waited);
    }
    assert_eq!(
        waited[..60],
        vec![Duration::ZERO; 60],
        "first 60 requests burst immediately"
    );
    assert!(
        waited[60] > Duration::ZERO,
        "61st request waits for the window"
    );
}

// ──────────────────────────────────────────────
// 3. Identical hydration is idempotent (failing first:
//    re-hydrating identical bars bumped the revision / re-computed).
// ──────────────────────────────────────────────

fn session() -> SessionId {
    SessionId::new(MarketDate::new(2024, 1, 2))
}

fn aapl() -> Symbol {
    Symbol::parse_qualified("US.AAPL").unwrap()
}

fn qqq() -> Symbol {
    Symbol::parse_qualified("US.QQQ").unwrap()
}

fn bar(symbol: &Symbol, sid: SessionId, minute: u16, open: f64, close: f64) -> OneMinuteBar {
    let idx = MinuteIndex::try_new(minute).unwrap();
    OneMinuteBar::try_new(
        symbol.clone(),
        sid.timestamp_for_index(idx),
        "2024-01-02",
        open,
        open.max(close),
        open.min(close),
        close,
        100,
    )
    .unwrap()
}

fn new_runtime() -> RSPipelineRuntime {
    let mut runtime = RSPipelineRuntime::new();
    runtime.add_tracked_symbol(aapl(), qqq()).unwrap();
    runtime.start_session(session());
    runtime
}

#[test]
fn identical_hydration_does_not_bump_revision() {
    let mut runtime = new_runtime();
    let tracked: Vec<OneMinuteBar> = (0..20)
        .map(|minute| {
            bar(
                &aapl(),
                session(),
                minute,
                100.0 + f64::from(minute),
                100.0 + f64::from(minute) + 1.0,
            )
        })
        .collect();
    let bench: Vec<OneMinuteBar> = (0..20)
        .map(|minute| {
            bar(
                &qqq(),
                session(),
                minute,
                50.0 + f64::from(minute),
                50.0 + f64::from(minute) + 0.5,
            )
        })
        .collect();

    let first = runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &bench);
    assert!(first > 0, "first hydration computes samples");
    let revision_after_first = runtime.snapshot(&aapl()).expect("snapshot").revision;
    assert!(revision_after_first > 0);

    // Identical bars hydrated again: nothing recomputed, revision unchanged.
    let second = runtime.hydrate_historical(&aapl(), &qqq(), &tracked, &bench);
    assert_eq!(second, 0, "identical hydration must not recompute samples");
    assert_eq!(
        runtime.snapshot(&aapl()).expect("snapshot").revision,
        revision_after_first,
        "identical hydration must not bump the store revision"
    );
}
